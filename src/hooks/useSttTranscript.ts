import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import type { SttTranscript } from "@/types/bilibili";

// 预缓冲期间字幕可以领先数句，音频播放进度是唯一的显示时钟。
const FADE_OUT_MS = 700;
const MAX_PENDING = 32;
const LATE_GRACE_MS = 600;

/** 整句首次上屏后才开始计时，较长的字幕需要更多阅读时间。 */
function readingTimeMs(text: string) {
  let duration = 0;
  for (const char of text) {
    duration += char.charCodeAt(0) < 128 ? 65 : 155;
  }
  return Math.min(8000, Math.max(2400, duration));
}

interface Cue {
  text: string;
  startMs: number;
  speechEndMs: number;
  endMs: number;
  timed: boolean;
  continues: boolean;
}

export function useSttTranscript(syncDelayMs: number, player: RefObject<HTMLAudioElement | null>) {
  const [currentText, setCurrentText] = useState("");
  const [isSpeaking, setIsSpeaking] = useState(false);

  const syncDelayRef = useRef(syncDelayMs);
  const epochRef = useRef(-1);
  const originRef = useRef(0);
  const activeRef = useRef<Cue | null>(null);
  const pendingRef = useRef<Cue[]>([]);
  const rafRef = useRef<number | null>(null);

  useEffect(() => {
    syncDelayRef.current = syncDelayMs;
  }, [syncDelayMs]);

  const startRaf = useCallback(() => {
    if (rafRef.current !== null) return;
    const tick = () => {
      const audio = player.current;
      const position = (audio?.currentTime ?? 0) * 1000 - syncDelayRef.current;
      const pending = pendingRef.current;
      // 起播前不展示未来字幕。卡顿、窗口恢复或快进后，直接定位到当前句。
      while (pending.length && pending[0].startMs <= position) {
        if (pending[0].timed && (!audio || audio.paused)) break;
        const cue = pending.shift()!;
        if (cue.endMs <= position) continue;
        // 连续讲话分段定稿时，等下一段开始播放再把相邻短语同屏显示。
        const previous = activeRef.current;
        if (previous?.continues && cue.timed
          && cue.startMs >= previous.speechEndMs && cue.startMs - previous.speechEndMs <= 180
          && previous.text.length + cue.text.length <= 24
          && /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]$/u.test(previous.text)
          && /^[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u.test(cue.text)) {
          cue.text = previous.text + cue.text;
        }
        activeRef.current = cue;
        setCurrentText(cue.text);
        setIsSpeaking(true);
      }

      const active = activeRef.current;
      if (active && position >= active.endMs) {
        setIsSpeaking(false);
        if (position >= active.endMs + FADE_OUT_MS) {
          activeRef.current = null;
          setCurrentText("");
        }
      }
      rafRef.current = activeRef.current || pending.length ? requestAnimationFrame(tick) : null;
    };
    rafRef.current = requestAnimationFrame(tick);
  }, [player]);

  const handleTranscript = useCallback(
    (payload: SttTranscript) => {
      if (!payload.isFinal || !payload.text.trim() || payload.epoch < epochRef.current) return;
      const audio = player.current;
      const now = (audio?.currentTime ?? 0) * 1000;
      const timed = payload.startMs != null && payload.endMs != null;
      if (payload.epoch !== epochRef.current) {
        epochRef.current = payload.epoch;
        activeRef.current = null;
        pendingRef.current = [];
        setCurrentText("");
        setIsSpeaking(false);
        // 完整连接从零开始。中途开字幕或换模型时，将识别进度锚定到音频缓冲尾。
        const ranges = audio?.buffered;
        const edge = timed && ranges?.length ? ranges.end(ranges.length - 1) * 1000 : now;
        originRef.current = payload.fromStreamStart ? 0 : edge - payload.audioTsMs;
      }
      const startMs = originRef.current + (payload.startMs ?? payload.audioTsMs);
      const speechEndMs = originRef.current + (payload.endMs ?? payload.audioTsMs);
      // 允许稍晚定稿的快句至少展示一秒。过期积压仍由播放时钟淘汰。
      const position = now - syncDelayRef.current;
      const late = timed && position > startMs && position <= speechEndMs + LATE_GRACE_MS;
      const endMs = timed
        ? Math.max((late ? position : startMs) + 1000, speechEndMs + 150)
        : startMs + readingTimeMs(payload.text);
      // 长句定稿保留了切点后的音频，实际停顿收尾时则提交到当前音频末尾。
      const continues = timed && payload.endMs != null && payload.endMs < payload.audioTsMs;
      pendingRef.current.push({ text: payload.text, startMs, speechEndMs, endMs, timed, continues });
      if (pendingRef.current.length > MAX_PENDING) pendingRef.current.shift();
      startRaf();
    },
    [player, startRaf]
  );

  useTauriEvent<SttTranscript>("stt-transcript", handleTranscript);

  // Cleanup RAF on unmount
  useEffect(() => {
    return () => {
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
    };
  }, []);

  return { currentText, isSpeaking };
}
