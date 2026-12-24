import { useCallback, type RefObject } from "react";
import { createPortal } from "react-dom";
import { useSttTranscript } from "@/hooks/useSttTranscript";
import { useSettingsStore } from "@/stores/settings-store";
import { SubtitleOverlay } from "./SubtitleOverlay";

/** 时间轴随直播会话存活。吸附和紧凑模式只移除显示位置，字幕变化只渲染这一层。 */
export function LiveCaptions({ player, target }: {
  player: RefObject<HTMLAudioElement | null>;
  target: HTMLDivElement | null;
}) {
  const delay = useSettingsStore(s => s.settings.stt.syncDelayMs);
  const getTime = useCallback(() => player.current?.currentTime ?? 0, [player]);
  const { currentText, isSpeaking } = useSttTranscript(delay, getTime);
  return target ? createPortal(<SubtitleOverlay text={currentText} isSpeaking={isSpeaking} />, target) : null;
}
