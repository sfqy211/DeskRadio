import { i18n as desktopI18n } from "@/i18n";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import Mpegts from "mpegts.js";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import type { SttTranscript } from "@/types/bilibili";
import {
  applyAudioOutputDevice,
  outputDeviceLost,
  readAudioOutputTopology,
  type AudioOutputTopology,
} from "@/lib/audio-output";
import { tauriCommands } from "@/lib/tauri";
import { setDanmakuPlayback } from "@/stores/danmaku-store";
import { useSettingsStore } from "@/stores/settings-store";

/**
 * 全局音量联动：与听视频共用 settings.audio.defaultVolume。
 * 调节时立即更新内存 store 并跨窗口广播（避免切房/退房读到旧值），
 * 仅对磁盘持久化做 250ms 防抖；写回前同值短路，联动回声不会成环。
 */
let volumeCommitTimer: ReturnType<typeof setTimeout> | null = null;
function updateGlobalVolume(volume100: number) {
  const { settings, patchSettings } = useSettingsStore.getState();
  if (settings.audio.defaultVolume === volume100) return;
  patchSettings({ audio: { ...settings.audio, defaultVolume: volume100 } });
  if (volumeCommitTimer) clearTimeout(volumeCommitTimer);
  volumeCommitTimer = setTimeout(() => {
    volumeCommitTimer = null;
    void useSettingsStore.getState().saveSettings();
  }, 250);
}

function flushPendingAudioSave() {
  if (!volumeCommitTimer) return;
  clearTimeout(volumeCommitTimer);
  volumeCommitTimer = null;
  void useSettingsStore.getState().saveSettings();
}

interface AudioPlayerState {
  isPlaying: boolean;
  isConnecting: boolean;
  volume: number;
  error: string | null;
}

/** 重连初始退避 */
const RECONNECT_DELAY_MS = 4000;
/** 重连退避上限：房间在线期间无限重试，最快 30 秒一次 */
const RECONNECT_MAX_DELAY_MS = 30_000;
/** 停滞看门狗巡检周期 */
const WATCHDOG_INTERVAL_MS = 5000;
/** 播放中 currentTime 连续无推进超过该时长视为静默断流（缓冲耗尽/上游断开不触发 ERROR） */
const WATCHDOG_STALL_MS = 15_000;

// 语音约 2.5 秒分段，歌声每 3 秒判定。首句提前就绪时保留后续长句的提前量。
const MIN_BUFFER_SECONDS = 3.2;
const CAPTION_BUFFER_SECONDS = 3.5;
const BUFFER_TIMEOUT_MS = 10_000;

function bufferedEdge(audio: HTMLAudioElement) {
  const ranges = audio.buffered;
  return ranges.length ? ranges.end(ranges.length - 1) : 0;
}

/** 等待实际可播放的媒体时长。断网、切房或切换字幕时必须能退出。 */
function waitForCaptionBuffer(
  audio: HTMLAudioElement,
  signal: AbortSignal,
  streamEnded: () => boolean,
  captionReady: () => boolean,
) {
  return new Promise<void>((resolve) => {
    const finish = () => {
      clearInterval(poll);
      clearTimeout(timeout);
      signal.removeEventListener("abort", finish);
      resolve();
    };
    const check = () => {
      if (streamEnded()) return finish();
      const ranges = audio.buffered;
      for (let i = 0; i < ranges.length; i++) {
        if (ranges.start(i) > audio.currentTime + 0.1) break;
        const ahead = ranges.end(i) - audio.currentTime;
        if (ahead >= CAPTION_BUFFER_SECONDS || (ahead >= MIN_BUFFER_SECONDS && captionReady())) {
          finish();
          return;
        }
      }
    };
    const poll = setInterval(check, 80);
    const timeout = setTimeout(finish, BUFFER_TIMEOUT_MS);
    signal.addEventListener("abort", finish, { once: true });
    check();
  });
}

export function useAudioPlayer(roomId: number | null, defaultVolume = 0.8, defaultMuted = false) {
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const playerRef = useRef<Mpegts.Player | null>(null);
  const releasePlayback = useRef<((stopCaptions: boolean) => void) | null>(null);
  const pendingClear = useRef(Promise.resolve());
  const listening = useRef(false);
  const [bufferingCaptions, setBufferingCaptions] = useState(false);
  const firstCaption = useRef(false);
  useTauriEvent<SttTranscript>("stt-transcript", (line) => {
    if (line.isFinal && line.text.trim()) firstCaption.current = true;
  });
  const volumeRef = useRef(defaultVolume);
  const reconnectDelayRef = useRef(RECONNECT_DELAY_MS);
  const reconnectTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const destroyedRef = useRef(false);
  // 切房、停止和重复播放都会使前一次异步请求和播放器事件失效。
  const generation = useRef(0);
  const mutedRef = useRef(defaultMuted);
  /** 本会话是否成功播放过：区分"初始连接失败"（停止并报错）与"会话中断流"（无限退避重连） */
  const hasPlayedRef = useRef(false);
  const stallRef = useRef<{ time: number; at: number }>({ time: 0, at: Date.now() });
  const playRef = useRef<() => Promise<void>>(() => Promise.resolve());

  const [state, setState] = useState<AudioPlayerState>({
    isPlaying: false,
    isConnecting: false,
    volume: defaultVolume,
    error: null,
  });
  const [isMuted, setMutedState] = useState(defaultMuted);

  const setMuted = useCallback((next: boolean) => {
    const { settings, patchSettings, saveSettings } = useSettingsStore.getState();
    if (mutedRef.current === next && settings.audio.muted === next) return;
    mutedRef.current = next;
    if (audioRef.current) {
      audioRef.current.muted = next;
    }
    setMutedState(next);
    if (settings.audio.muted !== next) {
      if (volumeCommitTimer) {
        clearTimeout(volumeCommitTimer);
        volumeCommitTimer = null;
      }
      patchSettings({ audio: { ...settings.audio, muted: next } });
      void saveSettings();
    }
  }, []);

  const toggleMute = useCallback(() => {
    setMuted(!mutedRef.current);
  }, [setMuted]);

  // 设置变化时同步音量
  useEffect(() => {
    volumeRef.current = defaultVolume;
    if (audioRef.current) {
      audioRef.current.volume = defaultVolume;
    }
    setState((prev) => ({ ...prev, volume: defaultVolume }));
  }, [defaultVolume]);

  // 设置变化时同步静音状态
  useEffect(() => {
    mutedRef.current = defaultMuted;
    if (audioRef.current) {
      audioRef.current.muted = defaultMuted;
    }
    setMutedState(defaultMuted);
  }, [defaultMuted]);

  // 退房/窗口卸载时冲刷防抖中的音量保存，避免丢弃最后一次调节
  useEffect(() => {
    const handleFlush = () => flushPendingAudioSave();
    window.addEventListener("pagehide", handleFlush);
    window.addEventListener("beforeunload", handleFlush);
    return () => {
      window.removeEventListener("pagehide", handleFlush);
      window.removeEventListener("beforeunload", handleFlush);
      flushPendingAudioSave();
    };
  }, []);

  // 音频输出设备：手动切换时把当前 <audio> 切到目标设备；
  // 目标设备不可用时 helper 会回退系统默认
  const outputDeviceId = useSettingsStore((state) => state.settings.audio.outputDeviceId ?? "");
  const outputDeviceLostAction = useSettingsStore(
    (state) => state.settings.audio.outputDeviceLostAction ?? "continue"
  );
  useEffect(() => {
    const audio = audioRef.current;
    if (!audio) return;
    void applyAudioOutputDevice(audio, outputDeviceId);
  }, [outputDeviceId]);

  // 设备拓扑基线：判断一次 devicechange 是否属于「正在使用的设备消失」，
  // 必须基于变化前后两份快照（首次快照缺失时不断开，避免误伤）
  const outputTopologyRef = useRef<AudioOutputTopology | null>(null);
  useEffect(() => {
    let cancelled = false;
    void readAudioOutputTopology().then((topology) => {
      if (!cancelled && topology) outputTopologyRef.current = topology;
    });
    return () => { cancelled = true; };
  }, [outputDeviceId, outputDeviceLostAction]);

  const destroyPlayer = useCallback((stopCaptions = true) => {
    generation.current++;
    releasePlayback.current?.(stopCaptions);
    releasePlayback.current = null;
    setBufferingCaptions(false);
    // 取消待处理的重连
    if (reconnectTimerRef.current) {
      clearTimeout(reconnectTimerRef.current);
      reconnectTimerRef.current = null;
    }

    const player = playerRef.current;
    if (player) {
      playerRef.current = null;
      const audio = audioRef.current;
      audio?.pause();
      try {
        // mpegts.destroy 会卸载并解绑媒体元素。
        player.destroy();
      } catch {
        // 即使 MSE 在销毁时抛错，也要丢弃旧房间的媒体缓冲。
        if (audio) {
          audio.removeAttribute("src");
          audio.srcObject = null;
          audio.load();
        }
      }
    }
    setState((prev) => ({ ...prev, isPlaying: false, isConnecting: false, error: null }));
  }, []);

  // 在绘制新房间前停掉旧播放器。切房和关窗由后端清流、停字幕，
  // 避免旧房间的异步清理命令晚到，误伤新流。
  useLayoutEffect(() => {
    destroyedRef.current = false;
    reconnectDelayRef.current = RECONNECT_DELAY_MS;
    hasPlayedRef.current = false;

    return () => {
      destroyedRef.current = true;
      destroyPlayer(false);
    };
  }, [roomId, destroyPlayer]);

  // 统一的重连调度：房间在线期间无限指数退避，切房/退出（destroyed）后停止
  const scheduleReconnect = useCallback(
    (reason: string) => {
      if (destroyedRef.current) return;
      const delay = reconnectDelayRef.current;
      reconnectDelayRef.current = Math.min(delay * 2, RECONNECT_MAX_DELAY_MS);
      console.warn(`[audio] ${reason}，${delay / 1000}s 后重连`);
      destroyPlayer();
      setState((prev) => ({ ...prev, isPlaying: false, isConnecting: true, error: reason }));
      reconnectTimerRef.current = setTimeout(() => {
        if (!destroyedRef.current) void playRef.current();
      }, delay);
    },
    [destroyPlayer]
  );

  const play = useCallback(async () => {
    if (!roomId) return;

    // 先清理旧播放器和旧流
    destroyPlayer();
    const request = generation.current;
    const isCurrent = () => request === generation.current;
    const onFailure = (error: unknown) => {
      if (!isCurrent()) return;
      const reason = error instanceof Error ? error.message : desktopI18n.t("desktop:audio.loadFailed");
      if (!hasPlayedRef.current || /未开播|缺少流信息/.test(reason)) {
        listening.current = false;
        destroyPlayer();
        setState((prev) => ({ ...prev, error: reason }));
        return;
      }
      scheduleReconnect(desktopI18n.t("desktop:audio.loadFailedDetail", { value: reason }));
    };
    // getAudioStreamUrl 在后端原子地作废上一次请求，只需等显式停止完成。
    await pendingClear.current;

    if (!isCurrent()) return;
    destroyedRef.current = false;
    setState((prev) => ({ ...prev, isConnecting: true, error: null }));

    try {
      const streamInfo = await tauriCommands.room.getAudioStreamUrl(roomId);
      if (!isCurrent()) return;

      const audio = audioRef.current;
      if (!audio) {
        listening.current = false;
        setState((prev) => ({ ...prev, isConnecting: false, error: desktopI18n.t("desktop:audio.notReady") }));
        return;
      }

      if (!Mpegts.isSupported()) {
        listening.current = false;
        setState((prev) => ({ ...prev, isConnecting: false, error: desktopI18n.t("desktop:audio.mse") }));
        return;
      }

      const player = Mpegts.createPlayer(
        {
          type: "flv",
          isLive: true,
          url: streamInfo.proxyUrl,
        },
        {
          enableStashBuffer: false,
          stashInitialSize: 128,
          autoCleanupSourceBuffer: true,
        }
      );

      let loaded = false;
      let syncing = false;
      let mode: AbortController | undefined;
      let tailTimer: ReturnType<typeof setTimeout> | undefined;
      const onStreamEnd = (reason: string) => {
        if (!isCurrent() || tailTimer !== undefined) return;
        const remaining = bufferedEdge(audio) - audio.currentTime;
        if (!syncing || remaining < 0.2 || audio.error) {
          scheduleReconnect(reason);
          return;
        }
        // 上游已结束时仍有整段未播放的缓冲，等播完再重连。
        const reconnect = () => {
          if (isCurrent()) scheduleReconnect(reason);
        };
        audio.addEventListener("ended", reconnect, { once: true, signal: mode?.signal });
        tailTimer = setTimeout(reconnect, (remaining + 1) * 1000);
      };

      player.on(Mpegts.Events.ERROR, (errorType, errorDetail, errorInfo) => {
        if (!isCurrent()) return;
        console.error("[audio] mpegts error:", errorType, errorDetail, errorInfo);
        const msg =
          (errorInfo as { msg?: string } | undefined)?.msg || desktopI18n.t("desktop:audio.streamError");
        onStreamEnd(desktopI18n.t("desktop:audio.streamErrorDetail", { value: msg }));
      });
      // 上游（CDN/代理）断开时直播流会"正常"结束，不触发 ERROR，必须单独接住
      player.on(Mpegts.Events.LOADING_COMPLETE, () => {
        if (!isCurrent()) return;
        onStreamEnd(desktopI18n.t("desktop:audio.upstreamClosed"));
      });

      playerRef.current = player;
      player.attachMediaElement(audio);

      // 播放前设置音量与静音态
      audio.volume = volumeRef.current;
      audio.muted = mutedRef.current;
      // 起播前重新应用输出设备：暂停期间设备可能被拔插或切换过
      await applyAudioOutputDevice(
        audio,
        useSettingsStore.getState().settings.audio.outputDeviceId ?? ""
      );

      if (!isCurrent()) return;

      const resume = async (signal: AbortSignal) => {
        if (syncing) {
          setBufferingCaptions(true);
          await waitForCaptionBuffer(audio, signal, () => tailTimer !== undefined, () => firstCaption.current);
          if (signal.aborted) return;
        }
        setBufferingCaptions(false);
        stallRef.current = { time: audio.currentTime, at: Date.now() };
        try {
          await player.play();
        } catch (error) {
          if (!signal.aborted) onFailure(error);
        }
      };

      // 连接建立前先接入识别器，确保播放器和识别器从同一个 FLV 头开始计时。
      const applyCaptionMode = async (enabled: boolean) => {
        mode?.abort();
        mode = new AbortController();
        const { signal } = mode;
        const wasSynced = syncing;
        syncing = enabled;
        setBufferingCaptions(enabled);
        if (enabled) {
          firstCaption.current = false;
          player.pause();
          setDanmakuPlayback(audio);
          try {
            await tauriCommands.stt.start();
          } catch (error) {
            if (signal.aborted) return;
            console.warn("[audio] STT unavailable:", error);
            syncing = false;
            setDanmakuPlayback(null);
          }
        } else {
          setDanmakuPlayback(null);
          if (wasSynced) {
            void tauriCommands.stt.stop().catch(() => {});
            const liveEdge = bufferedEdge(audio) - 0.4;
            if (liveEdge > audio.currentTime) audio.currentTime = liveEdge;
          }
        }
        if (signal.aborted) return;
        if (!loaded) {
          player.load();
          loaded = true;
        }
        await resume(signal);
        if (signal.aborted) return;
        if (syncing) {
          // 网络中断耗尽缓冲后重建识别提前量，复用当前连接和识别器。
          audio.addEventListener("waiting", () => {
            if (audio.paused || audio.ended || tailTimer !== undefined) return;
            if (bufferedEdge(audio) - audio.currentTime > 0.3) return;
            firstCaption.current = false;
            player.pause();
            void resume(signal);
          }, { signal });
        }
        reconnectDelayRef.current = RECONNECT_DELAY_MS;
        hasPlayedRef.current = true;
        listening.current = true;
        setState((prev) => ({ ...prev, isPlaying: true, isConnecting: false }));
      };

      const captionsEnabled = (store: ReturnType<typeof useSettingsStore.getState>) =>
        store.sttAvailable && store.settings.stt.enabled;
      const unsubscribe = useSettingsStore.subscribe((next, previous) => {
        if (captionsEnabled(next) !== captionsEnabled(previous)) {
          void applyCaptionMode(captionsEnabled(next)).catch(onFailure);
        }
      });
      releasePlayback.current = (stopCaptions) => {
        if (tailTimer !== undefined) clearTimeout(tailTimer);
        mode?.abort();
        unsubscribe();
        setDanmakuPlayback(null);
        if (syncing && stopCaptions) void tauriCommands.stt.stop().catch(() => {});
      };
      await applyCaptionMode(captionsEnabled(useSettingsStore.getState()));
    } catch (error) {
      onFailure(error);
    }
  }, [roomId, destroyPlayer, scheduleReconnect]);

  playRef.current = play;

  // 自动播放控制首次进入；手动开始收听后连续切房也保持收听，直到显式停止。
  const autoPlay = useSettingsStore((store) => store.settings.audio.autoPlay);
  const previousRoom = useRef(roomId);
  useEffect(() => {
    const switched = previousRoom.current !== roomId;
    previousRoom.current = roomId;
    if (!roomId) listening.current = false;
    else if (autoPlay || (switched && listening.current)) void play();
  }, [roomId, autoPlay, play]);

  // 停滞看门狗：兜住不报错的死流（隐藏窗口节流、缓冲耗尽、CDN 静默断开）
  useEffect(() => {
    const timer = setInterval(() => {
      const audio = audioRef.current;
      if (!audio || destroyedRef.current || !playerRef.current || audio.paused) return;
      const now = Date.now();
      if (audio.currentTime !== stallRef.current.time) {
        stallRef.current = { time: audio.currentTime, at: now };
        return;
      }
      if (now - stallRef.current.at >= WATCHDOG_STALL_MS) {
        // 重连前先刷新水位，避免 destroyPlayer 尚未生效时重复触发
        stallRef.current = { time: audio.currentTime, at: now };
        scheduleReconnect(desktopI18n.t("desktop:audio.stalled"));
      }
    }, WATCHDOG_INTERVAL_MS);
    return () => clearInterval(timer);
  }, [scheduleReconnect]);

  const stop = useCallback(() => {
    listening.current = false;
    destroyPlayer();
    pendingClear.current = pendingClear.current
      .then(() => tauriCommands.room.clearAudioStream())
      .catch(() => {});
    return pendingClear.current;
  }, [destroyPlayer]);

  // 设备插拔：继续播放策略下重新应用输出设备；
  // 断开策略下检测到正在使用的设备被拔出，就停止并清理直播流
  useEffect(() => {
    const audio = audioRef.current;
    const mediaDevices = navigator.mediaDevices;
    if (!audio || !mediaDevices?.addEventListener) return;
    let disposed = false;

    const handleDeviceChange = () => {
      void (async () => {
        const next = await readAudioOutputTopology();
        const previous = outputTopologyRef.current;
        if (next) outputTopologyRef.current = next;
        if (disposed) return;

        const current = useSettingsStore.getState().settings.audio;
        const selected = current.outputDeviceId ?? "";
        if (current.outputDeviceLostAction === "disconnect") {
          if (outputDeviceLost(previous, next, selected)) {
            await stop();
          }
          return;
        }
        await applyAudioOutputDevice(audio, selected);
      })();
    };

    mediaDevices.addEventListener("devicechange", handleDeviceChange);
    return () => {
      disposed = true;
      mediaDevices.removeEventListener("devicechange", handleDeviceChange);
    };
  }, [stop]);

  const setVolume = useCallback((v: number) => {
    const clamped = Math.max(0, Math.min(1, v));
    // 同值短路：拖动重复 tick 与联动回声不再触发写回
    if (volumeRef.current === clamped) return;
    volumeRef.current = clamped;
    if (audioRef.current) {
      audioRef.current.volume = clamped;
    }
    setState((prev) => ({ ...prev, volume: clamped }));
    updateGlobalVolume(Math.round(clamped * 100));
  }, []);

  return {
    audioRef,
    isPlaying: state.isPlaying,
    bufferingCaptions,
    playbackSession: generation.current,
    isConnecting: state.isConnecting,
    isMuted,
    volume: state.volume,
    error: state.error,
    play,
    stop,
    setVolume,
    setMuted,
    toggleMute,
  };
}
