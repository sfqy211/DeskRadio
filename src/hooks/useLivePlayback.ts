import { useEffect, useRef } from "react";
import { useTranslation } from "@/i18n";
import { useAudioPlayer } from "@/hooks/useAudioPlayer";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";
import { useDanmakuStore } from "@/stores/danmaku-store";
import { useSettingsStore } from "@/stores/settings-store";

/** 一个直播会话只保留一个播放器。切换显示模式不会重建音频或语音识别管线。 */
export function useLivePlayback(roomId: number | null) {
  const { t } = useTranslation("danmaku");
  const liveMarkerTs = useDanmakuStore((state) => state.liveMarkerTs);
  const audioSettings = useSettingsStore((s) => s.settings.audio);
  const sttSettings = useSettingsStore((s) => s.settings.stt);
  const sttAvailable = useSettingsStore((s) => s.sttAvailable);
  const {
    audioRef,
    isPlaying: audioPlaying,
    isConnecting: audioConnecting,
    isMuted: audioMuted,
    volume: audioVolume,
    error: audioError,
    play: audioPlay,
    stop: audioStop,
    setVolume: audioSetVolume,
    toggleMute: audioToggleMute,
  } = useAudioPlayer(roomId, audioSettings.defaultVolume / 100);
  // 全局快捷键的音频动作：播放器状态在 webview 内，由 Rust 经事件转发到这里执行
  // playAudio/stopAudio 是 AI/MCP 的确定性控制（与 toggleAudio 的翻转语义区分开）
  useTauriEvent<string>("global-shortcut-action", (action) => {
    if (action === "toggleAudio") {
      if (audioPlaying) void audioStop();
      else void audioPlay();
    } else if (action === "playAudio") {
      if (!audioPlaying) void audioPlay();
    } else if (action === "stopAudio") {
      if (audioPlaying) void audioStop();
    } else if (action === "toggleMute") {
      audioToggleMute();
    }
  });

  // 自动播放音频
  useEffect(() => {
    if (roomId && audioSettings.autoPlay) {
      void audioPlay();
    }
  }, [roomId, audioSettings.autoPlay, audioPlay]);

  // 未开播时自动播放失败会停在错误态；收到"开播了"系统行且开着自动播放则自动续播
  const lastLiveMarkerRef = useRef(0);
  useEffect(() => {
    if (!liveMarkerTs || liveMarkerTs <= lastLiveMarkerRef.current) return;
    lastLiveMarkerRef.current = liveMarkerTs;
    if (roomId && audioSettings.autoPlay && !audioPlaying && !audioConnecting) {
      void audioPlay();
    }
  }, [liveMarkerTs, roomId, audioSettings.autoPlay, audioPlaying, audioConnecting, audioPlay]);

  // 音频播放 + 已启用实时字幕 → 启动 STT；任一条件消失就停止（包括在弹幕窗设置里
  // 关掉字幕）。只加启动不加停止的话，关掉开关后识别仍在后台跑，字幕也不会消失。
  useEffect(() => {
    if (!sttAvailable) return;
    if (audioPlaying && sttSettings.enabled) {
      tauriCommands.stt.start().catch(() => {});
    } else {
      tauriCommands.stt.stop().catch(() => {});
    }
  }, [audioPlaying, sttAvailable, sttSettings.enabled]);
  useEffect(() => {
    if (!sttAvailable) return;
    return () => {
      tauriCommands.stt.stop().catch(() => {});
    };
  }, [sttAvailable]);

  return {
    audioRef,
    captionsEnabled: sttAvailable && sttSettings.enabled,
    audio: {
      playing: audioPlaying, loading: audioConnecting, disabled: !roomId, error: audioError,
      volume: audioVolume * 100, muted: audioMuted,
      playLabel: t("playAudio"), pauseLabel: t("stopAudio"),
      onTogglePlay: () => { void (audioPlaying ? audioStop() : audioPlay()); },
      onToggleMute: () => {
        if (audioMuted) audioToggleMute();
        else if (audioVolume === 0) audioSetVolume(audioSettings.defaultVolume / 100);
        else audioToggleMute();
      },
      onVolumeChange: (volume: number) => { if (audioMuted) audioToggleMute(); audioSetVolume(volume / 100); },
    },
  };
}
