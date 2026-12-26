import { memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Gift, MessageSquare } from "lucide-react";
import { useTranslation } from "@/i18n";
import { compactCount, computeGiftTotal, formatGiftTotal } from "@/lib/danmaku-stats";
import { useDanmakuStore } from "@/stores/danmaku-store";
import { useMediaQuery } from "@/hooks/useMediaQuery";
import { useWindowDock } from "@/hooks/useWindowDock";
import { DanmakuColumn } from "@/components/danmaku/DanmakuColumn";
import { GiftColumn, type GiftFilterState } from "@/components/danmaku/GiftColumn";
import { AiInsightsPanel } from "@/components/danmaku/AiInsightsPanel";

const appWindow = getCurrentWindow();

/** 宽屏双列断点：两列各留约 250px；低于此宽度单列 + 顶部按钮切换 */
export const WIDE_LAYOUT_QUERY = "(min-width: 520px)";
export type LiveRoomTab = "danmaku" | "gift" | "ai";

/** 窄窗内容页签（弹幕 / 礼物 / AI）：放在音频栏中间，与音频控制、状态栏合并成一行。
 *  弹幕/礼物用图标承载数量与营收，减少顶栏独立状态项。 */
export function LiveRoomTabs({
  activeTab,
  onChange,
}: {
  activeTab: LiveRoomTab;
  onChange: (tab: LiveRoomTab) => void;
}) {
  const { t } = useTranslation("danmaku");
  const { t: translate } = useTranslation("desktop");
  const danmakuCount = useDanmakuStore((state) => state.danmakuCount);
  const giftMessages = useDanmakuStore((state) => state.giftMessages);
  const giftTotal = useMemo(() => computeGiftTotal(giftMessages), [giftMessages]);
  const danmakuValue = compactCount(danmakuCount);
  const giftValue = formatGiftTotal(giftTotal);

  const tabs: { key: LiveRoomTab; label: string; value?: string; content: ReactNode }[] = [
    {
      key: "danmaku",
      label: t("messages"),
      value: danmakuValue,
      content: (
        <>
          <MessageSquare className="h-3.5 w-3.5" strokeWidth={2.2} aria-hidden="true" />
          {danmakuValue ? <span className="tabular-nums">{danmakuValue}</span> : null}
        </>
      ),
    },
    {
      key: "gift",
      label: translate("liveWindow.gifts"),
      value: giftValue,
      content: (
        <>
          <Gift className="h-3.5 w-3.5" strokeWidth={2.2} aria-hidden="true" />
          {giftValue ? <span className="tabular-nums">{giftValue}</span> : null}
        </>
      ),
    },
    {
      key: "ai",
      label: translate("liveWindow.aiTab"),
      content: translate("liveWindow.aiTab"),
    },
  ];

  return (
    <div
      data-interactive=""
      className="danmaku-room-tabs flex shrink-0 items-center gap-0.5"
      role="tablist"
      aria-label={translate("liveWindow.contentTabs")}
    >
      {tabs.map(({ key, label, value, content }) => (
        <button
          key={key}
          type="button"
          role="tab"
          aria-selected={activeTab === key}
          aria-label={label}
          title={value ? `${label} · ${value}` : label}
          onClick={() => onChange(key)}
          className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] transition ${
            activeTab === key ? "bg-brand/10 text-brand" : "text-ink-muted"
          } hover:bg-[#ebebeb] dark:hover:bg-white/[0.04]`}
        >
          {content}
        </button>
      ))}
    </div>
  );
}
/** 侧边吸附展开动画期间抑制宽度变化重测的时长 */
const DOCK_RESIZE_SUPPRESS_MS = 600;

function handleBlankAreaMouseDown(event: React.MouseEvent<HTMLDivElement>, locked: boolean, passthrough: boolean) {
  if (locked || passthrough || event.button !== 0) return;
  if (event.target !== event.currentTarget) return;
  const el = event.currentTarget;
  const rect = el.getBoundingClientRect();
  // 滚动条实际宽度 = offsetWidth(含滚动条+边框) - clientWidth(含 padding，不含滚动条)。
  // 只排除滚动条真正占据的那一段 [rect.right - sb, rect.right]，不牵连 padding，
  // 这样判定宽度与滚动条实际宽度一致（经典与 overlay 滚动条都适用，overlay 时 sb=0）。
  const vScrollWidth = el.offsetWidth - el.clientWidth;
  if (vScrollWidth > 0 && event.clientX >= rect.right - vScrollWidth) return;
  const hScrollHeight = el.offsetHeight - el.clientHeight;
  if (hScrollHeight > 0 && event.clientY >= rect.bottom - hScrollHeight) return;
  void appWindow.startDragging();
}

export interface LiveRoomContentProps {
  roomId: number;
  fontSize: number;
  cachedEmotUrls: Set<string>;
  onMention: (username: string) => void;
  locked: boolean;
  passthrough: boolean;
  /** 当前内容页签（由外层与音频栏共享） */
  activeTab: LiveRoomTab;
  /** 实时字幕层等覆盖在内容区上的浮层 */
  overlay?: ReactNode;
}

/**
 * 直播弹幕内容区：
 * - 宽度足够时弹幕（左）与礼物（右）两列并排，中缝一条不可拖拽的分隔线；
 * - 小窗时只显示一列，页签由顶部音频栏统一承载（弹幕 / 礼物 / AI）；
 * - AI 页展示当前房间的实时解读结果。
 * 各栏自身是独立的 store 订阅组件，普通弹幕/礼物/活动消息互不触发重渲染。
 */
export const LiveRoomContent = memo(function LiveRoomContent({
  roomId,
  fontSize,
  cachedEmotUrls,
  onMention,
  locked,
  passthrough,
  activeTab,
  overlay,
}: LiveRoomContentProps) {
  const isWide = useMediaQuery(WIDE_LAYOUT_QUERY);
  const isAiView = activeTab === "ai";
  const [giftFilter, setGiftFilter] = useState<GiftFilterState>({
    showGift: true,
    showSuperChat: true,
    showGuard: true,
    batteryFilter: 0,
  });

  // 侧边吸附展开：展开瞬间宽度变化不重挂载行（沿用旧行为），收起→展开/恢复时各栏贴底
  const { phase: dockPhase } = useWindowDock();
  const prevDockPhaseRef = useRef(dockPhase);
  const suppressResizeUntilRef = useRef(0);
  const [scrollResetKey, setScrollResetKey] = useState(0);
  useEffect(() => {
    const prev = prevDockPhaseRef.current;
    prevDockPhaseRef.current = dockPhase;
    if (dockPhase === "expanded" && prev !== "expanded") {
      suppressResizeUntilRef.current = Date.now() + DOCK_RESIZE_SUPPRESS_MS;
    }
    if (prev === "collapsed" && (dockPhase === "expanded" || dockPhase === "normal")) {
      setScrollResetKey((key) => key + 1);
    }
  }, [dockPhase]);

  const onBlankMouseDown = useCallback(
    (event: React.MouseEvent<HTMLDivElement>) => handleBlankAreaMouseDown(event, locked, passthrough),
    [locked, passthrough],
  );

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
        <div className="flex min-h-0 flex-1 overflow-hidden">
          {isAiView ? (
            <AiInsightsPanel roomId={roomId} onBlankMouseDown={onBlankMouseDown} />
          ) : isWide ? (
            <>
              <DanmakuColumn
                fontSize={fontSize}
                cachedEmotUrls={cachedEmotUrls}
                onMention={onMention}
                onBlankMouseDown={onBlankMouseDown}
                scrollResetKey={scrollResetKey}
                suppressResizeUntilRef={suppressResizeUntilRef}
              />
              <div aria-hidden="true" className="flex w-2 shrink-0 justify-center">
                <div className="h-full w-px bg-subtle dark:bg-white/[0.08]" />
              </div>
              <GiftColumn
                fontSize={fontSize}
                cachedEmotUrls={cachedEmotUrls}
                onMention={onMention}
                onBlankMouseDown={onBlankMouseDown}
                scrollResetKey={scrollResetKey}
                suppressResizeUntilRef={suppressResizeUntilRef}
                filter={giftFilter}
                onFilterChange={setGiftFilter}
              />
            </>
          ) : activeTab === "danmaku" ? (
            <DanmakuColumn
              fontSize={fontSize}
              cachedEmotUrls={cachedEmotUrls}
              onMention={onMention}
              onBlankMouseDown={onBlankMouseDown}
              scrollResetKey={scrollResetKey}
              suppressResizeUntilRef={suppressResizeUntilRef}
            />
          ) : (
            <GiftColumn
              fontSize={fontSize}
              cachedEmotUrls={cachedEmotUrls}
              onMention={onMention}
              onBlankMouseDown={onBlankMouseDown}
              scrollResetKey={scrollResetKey}
              suppressResizeUntilRef={suppressResizeUntilRef}
              filter={giftFilter}
              onFilterChange={setGiftFilter}
            />
          )}
        </div>
      </div>
      {overlay}
    </div>
  );
});
