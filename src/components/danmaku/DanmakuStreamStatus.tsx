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
import { compactCount, computeGiftTotal, formatGiftTotal } from "@/lib/danmaku-stats";
import { useLiveDuration } from "@/hooks/useLiveDuration";
import { useMediaQuery } from "@/hooks/useMediaQuery";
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
  superChatCount: CircleDollarSign,
  guardCount: Anchor,
  liveDuration: Clock,
  onlineCount: Users,
  watchedCount: Eye,
  totalLikeCount: ThumbsUp,
};

/**
 * 弹幕窗口右上角信息栏：
 * - 默认单独显示直播时长与在线人数，其余项目收进一个触发按钮，悬浮或点击弹出；
 * - 弹幕数与礼物营收默认由内容页签承载，仅在宽窗无页签时通过 showMessageCounts 回退显示；
 * - 合并/单独显示由 appearance.statusBarMerged 配置。
 */
export const DanmakuStreamStatus = memo(function DanmakuStreamStatus({
  roomId,
  showMessageCounts = false,
}: {
  roomId: number | null;
  showMessageCounts?: boolean;
}) {
  const { t: translate } = useTranslation("desktop");
  const liveDuration = useLiveDuration(roomId);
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

  const giftTotal = useMemo(() => computeGiftTotal(giftMessages), [giftMessages]);

  const values: Record<StatusBarItemKey, string> = {
    superChatCount: superChatCount > 0 ? String(superChatCount) : "",
    guardCount: guardCount > 0 ? String(guardCount) : "",
    liveDuration: liveDuration ?? "",
    onlineCount: compactCount(onlineCount),
    watchedCount: compactCount(watchedCount),
    totalLikeCount: compactCount(totalLikeCount),
  };

  const compact = useMediaQuery("(max-width: 319px)");
  const standaloneItems = compact ? [] : STATUS_BAR_ITEMS.filter((key) => !mergedConfig[key]);
  const mergedItems = compact ? STATUS_BAR_ITEMS : STATUS_BAR_ITEMS.filter((key) => mergedConfig[key]);
  usePanelDismiss({ open: open && mergedItems.length > 0, onClose: close, ignoreRef: hostRef });

  return (
    <div className="ml-auto flex shrink-0 items-center gap-2 text-[11px] text-ink-muted">
      {wsStatus === "connecting" || wsStatus === "reconnecting" || wsStatus === "error" ? (
        <span role="status" title={wsError ?? undefined}>
          {translate(wsStatus === "error" ? "liveWindow.connectionError" : `liveWindow.${wsStatus}`)}
        </span>
      ) : null}
      {showMessageCounts && danmakuCount > 0 ? (
        <span className="flex items-center gap-1" title={translate("liveWindow.statusDanmakuCount")}>
          <MessageSquare className="h-3 w-3" />
          <span className="tabular-nums">{compactCount(danmakuCount)}</span>
        </span>
      ) : null}
      {showMessageCounts && giftTotal > 0 ? (
        <span className="flex items-center gap-1" title={translate("liveWindow.statusGiftTotal")}>
          <Gift className="h-3 w-3" />
          <span className="tabular-nums">{formatGiftTotal(giftTotal)}</span>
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
