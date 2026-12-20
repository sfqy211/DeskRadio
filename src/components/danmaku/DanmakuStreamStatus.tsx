import { memo, useCallback, useMemo, useRef, useState } from "react";
import {
  Anchor,
  BarChart3,
  CircleDollarSign,
  Clock,
  Eye,
  Gift,
  MessageSquare,
  ThumbsUp,
  Users,
  type LucideIcon,
} from "lucide-react";
import { useTranslation } from "@/i18n";
import { formatNumber } from "@/i18n/format";
import { usePanelDismiss } from "@/hooks/usePanelDismiss";
import {
  DEFAULT_STATUS_BAR_MERGED,
  STATUS_BAR_ITEMS,
  STATUS_BAR_LABEL_KEYS,
  type StatusBarItemKey,
} from "@/components/settings/constants";
import { useDanmakuStore } from "@/stores/danmaku-store";
import { useSettingsStore } from "@/stores/settings-store";

const STATUS_BAR_ICONS: Record<StatusBarItemKey, LucideIcon> = {
  danmakuCount: MessageSquare,
  giftTotal: Gift,
  superChatCount: CircleDollarSign,
  guardCount: Anchor,
  liveDuration: Clock,
  onlineCount: Users,
  watchedCount: Eye,
  totalLikeCount: ThumbsUp,
};

function compactCount(value: number): string {
  return value > 0 ? formatNumber(value, { notation: "compact", maximumFractionDigits: 1 }) : "";
}

/**
 * 弹幕窗口右上角信息栏：
 * - 默认只把「在线人数」「营收总数」单独显示在栏上，其余项目收进一个触发按钮，
 *   悬浮或点击后弹出全部合并项；
 * - 每一项即使暂无数据也保持渲染（值为空），有数据后再填入；
 * - 合并/单独显示由 appearance.statusBarMerged 配置。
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
  const mergedConfig = useSettingsStore(
    (state) => state.settings.appearance.statusBarMerged ?? DEFAULT_STATUS_BAR_MERGED,
  );

  const [open, setOpen] = useState(false);
  const [pinned, setPinned] = useState(false);
  const hostRef = useRef<HTMLDivElement | null>(null);
  const close = useCallback(() => {
    setPinned(false);
    setOpen(false);
  }, []);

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

  const values: Record<StatusBarItemKey, string> = {
    danmakuCount: danmakuCount > 0 ? String(danmakuCount) : "",
    giftTotal: giftTotal > 0
      ? formatNumber(giftTotal, { style: "currency", currency: "CNY", currencyDisplay: "narrowSymbol" })
      : "",
    superChatCount: superChatCount > 0 ? String(superChatCount) : "",
    guardCount: guardCount > 0 ? String(guardCount) : "",
    liveDuration: liveDuration ?? "",
    onlineCount: compactCount(onlineCount),
    watchedCount: compactCount(watchedCount),
    totalLikeCount: compactCount(totalLikeCount),
  };

  const standaloneItems = STATUS_BAR_ITEMS.filter((key) => !mergedConfig[key]);
  const mergedItems = STATUS_BAR_ITEMS.filter((key) => mergedConfig[key]);
  usePanelDismiss({ open: open && mergedItems.length > 0, onClose: close, ignoreRef: hostRef });

  return (
    <div className="ml-auto flex items-center gap-3 text-[11px] text-ink-muted">
      {wsStatus === "connecting" || wsStatus === "reconnecting" || wsStatus === "error" ? (
        <span role="status" title={wsError ?? undefined}>
          {translate(wsStatus === "error" ? "liveWindow.connectionError" : `liveWindow.${wsStatus}`)}
        </span>
      ) : null}
      {standaloneItems.map((key) => {
        const Icon = STATUS_BAR_ICONS[key];
        return (
          <span key={key} className="flex items-center gap-1" title={translate(STATUS_BAR_LABEL_KEYS[key])}>
            <Icon className="h-3 w-3" />
            <span>{values[key]}</span>
          </span>
        );
      })}
      {mergedItems.length > 0 && (
        <div
          ref={hostRef}
          className="danmaku-window-status"
          onMouseEnter={() => setOpen(true)}
          onMouseLeave={() => {
            if (!pinned) setOpen(false);
          }}
        >
          <button
            type="button"
            className={`danmaku-window-icon${open ? " is-active" : ""}`}
            title={translate("liveWindow.statusBar")}
            aria-label={translate("liveWindow.statusBar")}
            aria-haspopup="true"
            aria-expanded={open}
            onClick={() => {
              const next = !pinned;
              setPinned(next);
              setOpen(next);
            }}
          >
            <BarChart3 />
          </button>
          <div
            className={`danmaku-window-status-popup${open ? " is-open" : ""}`}
            role="group"
            aria-label={translate("liveWindow.statusBar")}
          >
            {mergedItems.map((key) => {
              const Icon = STATUS_BAR_ICONS[key];
              return (
                <div key={key} className="danmaku-window-status-row">
                  <Icon />
                  <span className="danmaku-window-status-label">{translate(STATUS_BAR_LABEL_KEYS[key])}</span>
                  <span className="danmaku-window-status-value">{values[key]}</span>
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
});
