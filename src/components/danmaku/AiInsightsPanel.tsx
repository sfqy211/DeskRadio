import { useEffect, useRef, useState } from "react";
import { Sparkles } from "lucide-react";
import { useTranslation } from "@/i18n";
import { formatDate } from "@/i18n/format";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";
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
 * 进入时从后端拉取历史，随后订阅 `ai-insight` 事件增量插入。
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
  const [loading, setLoading] = useState(true);
  const listRef = useRef<HTMLDivElement | null>(null);

  // 切换房间时清空并重新拉取；mock IPC 对未注册命令返回 undefined，需防御性归一化
  useEffect(() => {
    let cancelled = false;
    setInsights([]);
    setLoading(true);
    tauriCommands.ai
      .insightsList(roomId)
      .then((list) => {
        if (cancelled) return;
        setInsights((prev) => {
          const fetched = Array.isArray(list) ? list.slice(0, MAX_INSIGHTS) : [];
          if (prev.length === 0) return fetched;
          // 拉取期间可能已通过事件收到更新的解读，合并时保留并置顶
          const seen = new Set(fetched.map((item) => item.id));
          const pending = prev.filter((item) => !seen.has(item.id));
          return [...pending, ...fetched].slice(0, MAX_INSIGHTS);
        });
      })
      .catch(() => {
        if (!cancelled) setInsights([]);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [roomId]);

  useTauriEvent<AiInsight>("ai-insight", (insight) => {
    if (!insight || insight.roomId !== roomId) return;
    setInsights((prev) => {
      if (prev.some((item) => item.id === insight.id)) return prev;
      return [insight, ...prev].slice(0, MAX_INSIGHTS);
    });
  });

  // 新解读到达时若用户停留在顶部则贴顶显示，避免被新内容顶离视口
  const topId = insights[0]?.id;
  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    if (el.scrollTop <= 4) el.scrollTop = 0;
  }, [topId]);

  const handleClear = () => {
    void tauriCommands.ai.insightsClear(roomId).catch((error) => {
      console.error("Failed to clear AI insights:", error);
    });
    setInsights([]);
  };

  return (
    <div
      className="relative flex min-h-0 min-w-0 flex-1 flex-col"
      onMouseDown={onBlankMouseDown}
    >
      {insights.length === 0 ? (
        <div className="pointer-events-none flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-5 text-center">
          <Sparkles className="h-6 w-6 text-ink-muted opacity-60" />
          <p className="text-xs text-ink-muted">{t("liveWindow.aiTitle")}</p>
          <p className="text-[11px] leading-relaxed text-ink-muted opacity-70">
            {loading ? t("liveWindow.aiLoading") : t("liveWindow.aiEmptyHint")}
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
            {insights.map((insight) => (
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
                  {insight.model && (
                    <span className="min-w-0 truncate opacity-70">{insight.model}</span>
                  )}
                </div>
                <p className="whitespace-pre-wrap break-words text-xs leading-relaxed text-ink">
                  {insight.text}
                </p>
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
