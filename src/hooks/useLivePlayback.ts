import { useEffect, useRef } from "react";
import { useTranslation } from "@/i18n";
import { useAudioPlayer } from "@/hooks/useAudioPlayer";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { useDanmakuStore } from "@/stores/danmaku-store";
import { useSettingsStore } from "@/stores/settings-store";

/** 一个直播会话只保留一个播放器。切换显示模式不会重建音频或语音识别管线。 */
export function useLivePlayback(roomId: number | null) {
  const { t } = useTranslation("danmaku");
  const { t: desktop } = useTranslation("desktop");
  const liveMarkerTs = useDanmakuStore((state) => state.liveMarkerTs);
  const audioSettings = useSettingsStore((s) => s.settings.audio);
  const sttSettings = useSettingsStore((s) => s.settings.stt);
  const sttAvailable = useSettingsStore((s) => s.sttAvailable);
  const {
    audioRef,
    bufferingCaptions,
    playbackSession,
    isPlaying: audioPlaying,
    isConnecting: audioConnecting,
    isMuted: audioMuted,
    volume: audioVolume,
    error: audioError,
    play: audioPlay,
    stop: audioStop,
    setVolume: audioSetVolume,
    setMuted: audioSetMuted,
    toggleMute: audioToggleMute,
  } = useAudioPlayer(roomId, audioSettings.defaultVolume / 100, audioSettings.muted);
  // 全局快捷键的音频动作：播放器状态在 webview 内，由 Rust 经事件转发到这里执行
  // playAudio/stopAudio 是 AI/MCP 的确定性控制（与 toggleAudio 的翻转语义区分开）
  useTauriEvent<string>("global-shortcut-action", (action) => {
    if (action === "toggleAudio") {
      if (audioPlaying || bufferingCaptions) void audioStop();
      else void audioPlay();
    } else if (action === "playAudio") {
      if (!audioPlaying && !audioConnecting) void audioPlay();
    } else if (action === "stopAudio") {
      if (audioPlaying || bufferingCaptions) void audioStop();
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

  return {
    audioRef,
    captionsEnabled: sttAvailable && sttSettings.enabled,
    captionModelId: sttSettings.modelId,
    playbackSession,
    audio: {
      playing: audioPlaying, loading: audioConnecting || bufferingCaptions,
      cancelLoadingLabel: bufferingCaptions ? desktop("audioSettings.buffering") : undefined,
      disabled: !roomId, error: audioError,
      volume: audioVolume * 100, muted: audioMuted,
      playLabel: t("playAudio"), pauseLabel: t("stopAudio"),
      onTogglePlay: () => { void (audioPlaying || bufferingCaptions ? audioStop() : audioPlay()); },
      onToggleMute: () => {
        if (audioMuted) {
          audioSetMuted(false);
          if (audioVolume === 0) audioSetVolume(0.8);
        } else if (audioVolume === 0) {
          audioSetVolume(0.8);
        } else {
          audioSetMuted(true);
        }
      },
      onVolumeChange: (volume: number) => {
        audioSetVolume(volume / 100);
        if (volume > 0 && audioMuted) audioSetMuted(false);
      },
    },
  };
}
