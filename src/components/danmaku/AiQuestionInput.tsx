import { useRef, useState } from "react";
import { Loader2, Send, Sparkles } from "lucide-react";
import { useTranslation } from "@/i18n";
import { useAiAvailability } from "@/hooks/useAiAvailability";
import { useAiQuestionStore } from "@/stores/ai-question-store";
import { DanmakuInput } from "./DanmakuInput";

export function AiQuestionInput({ roomId, compact = false }: { roomId: number; compact?: boolean }) {
  const { t } = useTranslation("desktop");
  const { draft, questions, error, setDraft, ask } = useAiQuestionStore();
  const availability = useAiAvailability();
  const [fullscreen, setFullscreen] = useState(false);
  const submit = useRef<HTMLButtonElement>(null);
  const pending = questions[0]?.answer === "";
  const unavailable = availability?.available === false;
  const label = t("liveWindow.askAi");
  const errorLabels: Record<string, string> = {
    AI_NOT_CONFIGURED: t("liveWindow.aiConfigure"),
    AI_ROOM_CHANGED: t("liveWindow.aiRoomChanged"),
    AI_INVALID_QUESTION: t("liveWindow.aiQuestionLength"),
    AI_EMPTY_REPLY: t("liveWindow.aiEmptyReply"),
  };
  const errorMessage = error && Object.prototype.hasOwnProperty.call(errorLabels, error)
    ? errorLabels[error]
    : error;
  const placeholder = unavailable
    ? t("liveWindow.aiUnavailable")
    : pending
      ? t("liveWindow.aiThinking")
      : t("liveWindow.aiQuestionPlaceholder");

  return (
    <div data-interactive="" className={compact ? "min-w-0 flex-1" : "danmaku-bg-panel px-3 py-2"}>
      {errorMessage && !unavailable && !compact && (
        <p role="alert" className="mb-1.5 max-h-16 overflow-auto break-words text-xs text-rose-600 dark:text-rose-400">
          {errorMessage}
        </p>
      )}
      <div
        className="danmaku-bg-bar danmaku-compose-field flex items-center rounded ring-1 ring-inset ring-brand/25 focus-within:ring-brand/60"
        title={unavailable ? t("liveWindow.aiUnavailable") : errorMessage ?? label}
      >
        <Sparkles aria-hidden="true" className="ml-2.5 h-3.5 w-3.5 shrink-0 text-brand" />
        <DanmakuInput
          multiline={!compact}
          value={draft}
          onChange={setDraft}
          onSend={(text) => void ask(roomId, text)}
          maxLength={512}
          disabled={pending || unavailable}
          fullscreenSessionKey={`ai:${roomId}`}
          onFullscreenInputActiveChange={setFullscreen}
          fullscreenSubmit={{ button: submit, label }}
          aria-label={label}
          placeholder={placeholder}
          className={`min-w-0 flex-1 resize-none bg-transparent px-2 text-sm text-ink outline-none placeholder:text-ink-muted ${compact ? "py-1" : "min-h-[40px] py-2.5"}`}
        />
        <button
          type="button"
          ref={submit}
          title={unavailable ? t("liveWindow.aiUnavailable") : label}
          aria-label={label}
          disabled={unavailable || pending || (!fullscreen && !draft.trim())}
          onClick={() => { if (!fullscreen) void ask(roomId, draft); }}
          className="mr-1 flex h-8 w-8 shrink-0 items-center justify-center rounded text-brand hover:bg-brand/10 disabled:cursor-not-allowed disabled:opacity-50"
        >
          {pending ? <Loader2 className="h-4 w-4 animate-spin" /> : <Send className="h-4 w-4" />}
        </button>
      </div>
    </div>
  );
}
