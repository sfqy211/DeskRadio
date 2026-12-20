import { memo, useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useTranslation } from "@/i18n";
import { useMediaQuery } from "@/hooks/useMediaQuery";
import { useWindowDock } from "@/hooks/useWindowDock";
import { DanmakuColumn } from "@/components/danmaku/DanmakuColumn";
import { GiftColumn, type GiftFilterState } from "@/components/danmaku/GiftColumn";
import { AiInsightsPanel } from "@/components/danmaku/AiInsightsPanel";

const appWindow = getCurrentWindow();

/** 宽屏双列断点：两列各留约 250px；低于此宽度单列 + 顶部按钮切换 */
const WIDE_LAYOUT_QUERY = "(min-width: 520px)";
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
  /** 实时字幕层等覆盖在内容区上的浮层 */
  overlay?: ReactNode;
}

/**
 * 直播弹幕内容区：
 * - 宽度足够时弹幕（左）与礼物（右）两列并排，中缝一条不可拖拽的分隔线；
 * - 小窗时只显示一列，顶部用按钮在弹幕 / 礼物 / AI 之间切换（默认弹幕）；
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
  overlay,
}: LiveRoomContentProps) {
  const { t } = useTranslation("danmaku");
  const { t: translate } = useTranslation("desktop");
  const isWide = useMediaQuery(WIDE_LAYOUT_QUERY);
  const [activeTab, setActiveTab] = useState<"danmaku" | "gift" | "ai">("danmaku");
  const isAiView = activeTab === "ai";
  // 宽屏双列模式没有 Tab 栏；AI 视图下保留 Tab 栏，方便切回弹幕/礼物
  const showTabBar = !isWide || isAiView;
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
        {showTabBar && (
          <div data-interactive="" className="flex shrink-0 items-center gap-1 px-2.5 py-1">
            {([
              ["danmaku", t("messages")],
              ["gift", translate("liveWindow.gifts")],
              ["ai", translate("liveWindow.aiTab")],
            ] as const).map(([tab, label]) => (
              <button
                key={tab}
                type="button"
                aria-pressed={activeTab === tab}
                onClick={() => setActiveTab(tab)}
                className={`rounded px-1.5 py-0.5 text-xs transition ${
                  activeTab === tab ? "bg-brand/10 text-brand" : "text-ink-muted"
                } hover:bg-[#ebebeb] dark:hover:bg-white/[0.04]`}
              >
                {label}
              </button>
            ))}
          </div>
        )}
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
