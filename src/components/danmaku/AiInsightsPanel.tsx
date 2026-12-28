import { useCallback, useEffect, useRef, useState } from "react";
import { CircleAlert, Sparkles } from "lucide-react";
import { useTranslation } from "@/i18n";
import { formatDate } from "@/i18n/format";
import { useAiAvailability } from "@/hooks/useAiAvailability";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";
import { useAiQuestionStore } from "@/stores/ai-question-store";
import type { AiInsight } from "@/types/ai";

/** 列表最多保留的解读条数（新消息从顶部插入） */
const MAX_INSIGHTS = 50;

function formatInsightTime(createdAt: number): string {
  const date = new Date(createdAt * 1000);
  if (!Number.isFinite(date.getTime())) return "";
  return formatDate(date, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

/**
 * 直播弹幕窗「AI」页：展示实时解读结果（内置 AI 解读与 MCP 推送）。
 * 先订阅事件再拉取历史，同 ID 的修订保留原卡位置。
 */
export function AiInsightsPanel({
  roomId,
  onBlankMouseDown,
}: {
  roomId: number;
  onBlankMouseDown?: (event: React.MouseEvent<HTMLDivElement>) => void;
}) {
  const { t } = useTranslation("desktop");
  const [insights, setInsights] = useState<AiInsight[]>([]);
  const questions = useAiQuestionStore((state) => state.questions);
  const [loading, setLoading] = useState(true);
  const [historyCard, setHistoryCard] = useState<AiInsight | null>(null);
  const availability = useAiAvailability();
  const listRef = useRef<HTMLDivElement | null>(null);
  const historyRequest = useRef(0);

  // 切换房间时清空并重新拉取；mock IPC 对未注册命令返回 undefined，需防御性归一化
  useEffect(() => {
    setInsights([]);
    setHistoryCard(null);
    setLoading(true);
    return () => {
      historyRequest.current++;
    };
  }, [roomId]);

  const loadHistory = useCallback(async () => {
    const request = ++historyRequest.current;
    const list = await tauriCommands.ai.insightsList(roomId).catch(() => []);
    if (request !== historyRequest.current) return;
    setInsights((prev) => {
      if (!Array.isArray(list)) return prev;
      const incoming = new Map(prev.map((card) => [card.id, card]));
      const history = list.map((card) => {
        const event = incoming.get(card.id);
        incoming.delete(card.id);
        return event && (event.updatedAt ?? 0) >= (card.updatedAt ?? 0) ? event : card;
      });
      return [...incoming.values(), ...history].slice(0, MAX_INSIGHTS);
    });
    setLoading(false);
  }, [roomId]);

  useTauriEvent<AiInsight>("ai-insight", (insight) => {
    if (!insight || insight.roomId !== roomId) return;
    setInsights((prev) => {
      const index = prev.findIndex((item) => item.id === insight.id);
      if (index < 0) {
        return [insight, ...prev].slice(0, MAX_INSIGHTS);
      }
      if (!insight.updatedAt || insight.updatedAt < (prev[index].updatedAt ?? 0)) return prev;
      const updated = [...prev];
      updated[index] = insight;
      return updated;
    });
  }, { onReady: loadHistory });

  const cards = [...questions, ...insights].sort((a, b) => b.createdAt - a.createdAt);
  // 提问时回到顶部查看回答；自动解读到达时保留用户的阅读位置。
  const topId = cards[0]?.id;
  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    if (el.scrollTop <= 4) el.scrollTop = 0;
  }, [topId]);
  const latestQuestion = questions[0]?.id;
  useEffect(() => {
    if (latestQuestion && listRef.current) listRef.current.scrollTop = 0;
  }, [latestQuestion]);

  const handleClear = () => {
    useAiQuestionStore.getState().reset(roomId);
    historyRequest.current++;
    setLoading(false);
    void tauriCommands.ai.insightsClear(roomId).catch((error) => {
      console.error("Failed to clear AI insights:", error);
    });
    setInsights([]);
  };

  if (historyCard) {
    return (
      <div
        className="relative flex min-h-0 min-w-0 flex-1 flex-col"
        onMouseDown={onBlankMouseDown}
      >
        <div
          data-interactive=""
          className="flex shrink-0 items-center justify-between gap-2 px-2.5 py-2"
          onMouseDown={onBlankMouseDown}
        >
          <span className="min-w-0 truncate text-xs font-medium text-ink">
            {t("liveWindow.aiHistoryTitle")}
          </span>
          <button
            type="button"
            className="shrink-0 text-xs text-ink-muted hover:text-brand"
            onClick={() => setHistoryCard(null)}
          >
            {t("liveWindow.aiHistoryClose")}
          </button>
        </div>
        <div
          className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto px-2.5 pb-2"
          onMouseDown={onBlankMouseDown}
        >
          {[...historyCard.history!].reverse().map((revision, index) => (
            <div
              key={`${revision.updatedAt}-${index}`}
              className="flex-none overflow-hidden rounded-md border border-subtle bg-black/[0.04] px-2.5 py-2 dark:bg-white/[0.05]"
            >
              <div className="mb-1.5 text-[11px] leading-4 text-ink-muted">
                {formatInsightTime(revision.updatedAt)}
              </div>
              <p className="m-0 whitespace-pre-wrap break-words text-xs leading-5 text-ink">
                {revision.text}
              </p>
            </div>
          ))}
        </div>
      </div>
    );
  }

  const aiUnavailable = availability?.available === false;

  return (
    <div
      className="relative flex min-h-0 min-w-0 flex-1 flex-col"
      onMouseDown={onBlankMouseDown}
    >
      {aiUnavailable && (
        <div
          role="alert"
          className="mx-2.5 mt-2 flex shrink-0 items-start gap-2 rounded-md border border-amber-500/25 bg-amber-500/10 px-2.5 py-2 text-[11px] leading-relaxed text-amber-700 dark:text-amber-300"
        >
          <CircleAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span>{t("liveWindow.aiUnavailable")}</span>
        </div>
      )}
      {cards.length === 0 ? (
        <div className="pointer-events-none flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-5 text-center">
          <Sparkles className="h-6 w-6 text-ink-muted opacity-60" />
          <p className="text-xs text-ink-muted">{t("liveWindow.aiTitle")}</p>
          <p className="text-[11px] leading-relaxed text-ink-muted opacity-70">
            {loading
              ? t("liveWindow.aiLoading")
              : aiUnavailable
                ? t("liveWindow.aiUnavailableHint")
                : t("liveWindow.aiEmptyHint")}
          </p>
        </div>
      ) : (
        <>
          <div
            data-interactive=""
            className="flex shrink-0 items-center justify-between gap-1 px-2.5 py-1"
            onMouseDown={onBlankMouseDown}
          >
            <span className="text-xs text-ink-muted">{t("liveWindow.aiTitle")}</span>
            <button
              type="button"
              onClick={handleClear}
              className="rounded px-1.5 py-0.5 text-xs text-ink-muted transition hover:bg-[#ebebeb] hover:text-ink dark:hover:bg-white/[0.04]"
            >
              {t("liveWindow.aiClear")}
            </button>
          </div>
          <div
            ref={listRef}
            className="min-h-0 flex-1 space-y-2 overflow-y-auto px-2.5 pb-2"
            onMouseDown={onBlankMouseDown}
          >
            {cards.map((insight) => "question" in insight ? (
              <div
                key={insight.id}
                className="rounded-md border border-brand/20 bg-brand/5 px-2 py-1.5 text-xs leading-relaxed"
                onMouseDown={onBlankMouseDown}
              >
                <div className="mb-1 flex items-center gap-1.5 text-[11px] text-ink-muted">
                  <span className="font-medium text-brand">{t("liveWindow.aiMyQuestion")}</span>
                  <span className="tabular-nums">{formatInsightTime(insight.createdAt)}</span>
                </div>
                <p className="whitespace-pre-wrap break-words font-medium text-ink">{insight.question}</p>
                <div className="mt-1.5 flex items-start gap-1.5 border-t border-brand/15 pt-1.5">
                  <Sparkles className="mt-0.5 h-3.5 w-3.5 shrink-0 text-brand" aria-hidden="true" />
                  <p aria-live="polite" className="min-w-0 whitespace-pre-wrap break-words text-ink">
                    {insight.answer || t("liveWindow.aiThinking")}
                  </p>
                </div>
              </div>
            ) : (
              <div
                key={insight.id}
                className="rounded-md border border-subtle bg-black/[0.02] px-2 py-1.5 dark:bg-white/[0.03]"
                onMouseDown={onBlankMouseDown}
              >
                <div className="mb-1 flex items-center gap-1.5 text-[11px] text-ink-muted">
                  <span className="shrink-0 rounded bg-brand/10 px-1 py-px text-brand">
                    {insight.source === "internal"
                      ? t("liveWindow.aiSourceInternal")
                      : t("liveWindow.aiSourceMcp")}
                  </span>
                  <span className="shrink-0 tabular-nums">
                    {formatInsightTime(insight.createdAt)}
                  </span>
                  {insight.updatedAt && (
                    <span className="shrink-0 tabular-nums">
                      {t("liveWindow.aiUpdated", { time: formatInsightTime(insight.updatedAt) })}
                    </span>
                  )}
                  {insight.model && (
                    <span className="min-w-0 truncate opacity-70">{insight.model}</span>
                  )}
                </div>
                <p className="whitespace-pre-wrap break-words text-xs leading-relaxed text-ink">
                  {insight.text}
                </p>
                {insight.history?.length ? (
                  <button
                    type="button"
                    className="mt-1 text-[11px] text-ink-muted hover:text-brand"
                    onClick={() => setHistoryCard(insight)}
                  >
                    {t("liveWindow.aiHistory", { count: insight.history.length })}
                  </button>
                ) : null}
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
