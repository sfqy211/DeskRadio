import { memo, useMemo } from "react";
import { Clock, Eye, Gift, MessageSquare, ThumbsUp, Users } from "lucide-react";
import { useTranslation } from "@/i18n";
import { formatNumber } from "@/i18n/format";
import { useDanmakuStore } from "@/stores/danmaku-store";

/**
 * 弹幕窗口状态栏：单独订阅计数器/礼物汇总/连接状态，
 * 消息流变化只重渲染这一小段，不带动整个弹幕页。
 */
export const DanmakuStreamStatus = memo(function DanmakuStreamStatus({
  liveDuration,
}: {
  liveDuration: string | null;
}) {
  const { t: translate } = useTranslation("desktop");
  const wsStatus = useDanmakuStore((state) => state.wsStatus);
  const wsError = useDanmakuStore((state) => state.lastError);
  const danmakuCount = useDanmakuStore((state) => state.danmakuCount);
  const superChatCount = useDanmakuStore((state) => state.superChatCount);
  const guardCount = useDanmakuStore((state) => state.guardCount);
  const onlineCount = useDanmakuStore((state) => state.onlineCount);
  const watchedCount = useDanmakuStore((state) => state.watchedCount);
  const totalLikeCount = useDanmakuStore((state) => state.totalLikeCount);
  const giftMessages = useDanmakuStore((state) => state.giftMessages);

  const giftTotal = useMemo(() => {
    let total = 0;
    for (const m of giftMessages) {
      if (m.type === "gift") {
        total += (m.price ?? 0) * (m.count ?? 1) / 1000; // 金瓜子 → 人民币
      } else if (m.type === "superChat") {
        total += m.price ?? 0; // SC price 已是人民币
      }
    }
    return total;
  }, [giftMessages]);

  return (
    <span className="ml-auto flex items-center gap-3 text-[11px] text-ink-muted">
      {wsStatus === "connecting" || wsStatus === "reconnecting" || wsStatus === "error" ? (
        <span role="status" title={wsError ?? undefined}>
          {translate(wsStatus === "error" ? "liveWindow.connectionError" : `liveWindow.${wsStatus}`)}
        </span>
      ) : null}
      {danmakuCount > 0 && (
        <span className="flex items-center gap-1">
          <MessageSquare className="h-3 w-3" />
          {danmakuCount}
        </span>
      )}
      {giftTotal > 0 && (
        <span className="flex items-center gap-1">
          <Gift className="h-3 w-3" />
          {formatNumber(giftTotal, { style: "currency", currency: "CNY", currencyDisplay: "narrowSymbol" })}
          {superChatCount > 0 && (
            <span className="text-ink-muted">({superChatCount}SC)</span>
          )}
          {guardCount > 0 && (
            <span className="text-ink-muted">({translate("liveWindow.guardCount", { count: guardCount })})</span>
          )}
        </span>
      )}
      {liveDuration && (
        <span className="flex items-center gap-1">
          <Clock className="h-3 w-3" />
          {liveDuration}
        </span>
      )}
      {onlineCount > 0 && (
        <span className="flex items-center gap-1">
          <Users className="h-3 w-3" />
          {formatNumber(onlineCount, { notation: "compact", maximumFractionDigits: 1 })}
        </span>
      )}
      {watchedCount > 0 && (
        <span className="flex items-center gap-1" title={translate("liveWindow.watched")}>
          <Eye className="h-3 w-3" />
          {formatNumber(watchedCount, { notation: "compact", maximumFractionDigits: 1 })}
        </span>
      )}
      {totalLikeCount > 0 && (
        <span className="flex items-center gap-1">
          <ThumbsUp className="h-3 w-3" />
          {formatNumber(totalLikeCount, { notation: "compact", maximumFractionDigits: 1 })}
        </span>
      )}
    </span>
  );
});
