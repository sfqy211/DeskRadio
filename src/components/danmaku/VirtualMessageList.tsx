import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ChevronDown } from "lucide-react";
import { useAutoScroll } from "@/hooks/useAutoScroll";
import { ActivityActionIcon, describeActivity } from "@/components/danmaku/ActivityActionIcon";
import { DanmakuMessageItem } from "@/components/danmaku/DanmakuMessageItem";
import type { DanmakuMessage } from "@/types/danmaku";

/**
 * 行高估计值必须＝真实行高：共享组件的 .danmaku-message 是 24px 行高 + 8px 下间距，
 * 外层包裹容器实测 offsetHeight 为 32px。偏小会在 measureElement 回填前先按偏小
 * 高度排布，刷屏/滚动时一屏十几行累积错位，表现为「行与行压在一起」。
 */
const ROW_ESTIMATE_PX = 32;
/** 宽度变化后重测的防抖：持续拖动窗口大小时合并到停稳后一次 */
const RESIZE_EPOCH_DEBOUNCE_MS = 200;

function messageKey(message: DanmakuMessage): string {
  return `${message.roomId}-${message.id}-${message.timestamp}`;
}

/** 三栏列表共用的渲染入参（由内容区/栏组件透传） */
export interface MessageListCommonProps {
  fontSize: number;
  cachedEmotUrls: Set<string>;
  onMention: (username: string) => void;
  onBlankMouseDown: (event: React.MouseEvent<HTMLDivElement>) => void;
  scrollResetKey: number;
  suppressResizeUntilRef: RefObject<number>;
}

export interface VirtualMessageListProps extends MessageListCommonProps {
  messages: DanmakuMessage[];
  /** 累计从列表头部裁掉的条数：变化时整列重挂并补偿滚动位置 */
  dropped: number;
  emptyText: string;
  /** 滚动容器内边距（各栏沿用旧布局的 padding） */
  scrollClassName: string;
  /** 活动栏列表：每行前置动作图标区分进场/点赞/关注等（并隐藏原始动作文案） */
  activityIcons?: boolean;
  /** 生产环境禁用空白区域右键菜单（开发环境保留元素检查） */
  disableBlankContextMenu?: boolean;
}

/**
 * 单栏虚拟消息列表：虚拟滚动、行高测量、贴底跟随、滑窗裁剪与宽度变化后的重测自愈。
 * 每栏各自持有一份实例——礼物消息到达不会触发弹幕栏/活动栏的渲染与测量。
 */
export function VirtualMessageList({
  messages,
  dropped,
  fontSize,
  cachedEmotUrls,
  onMention,
  emptyText,
  scrollClassName,
  scrollResetKey,
  suppressResizeUntilRef,
  onBlankMouseDown,
  activityIcons = false,
  disableBlankContextMenu = false,
}: VirtualMessageListProps) {
  const { scrollRef, attachScrollRef, isAtBottom, checkAtBottom, scrollToBottom } = useAutoScroll(messages);

  const virtualizer = useVirtualizer({
    count: messages.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_ESTIMATE_PX,
    overscan: 10,
    // 重连时系统消息可能复用同一秒的 ID。加上累计序号，避免 React 留下重复行。
    getItemKey: (index) => `${messageKey(messages[index])}:${dropped + index}`,
  });

  // 滑窗裁剪 / 容器宽度变化后的虚拟器自愈：measure() 只清缓存不重触发行的 ref 测量，
  // 因此这里递增 epoch 编进行 key，强制可见行卸载重挂、完整重新测量。
  const [listEpoch, setListEpoch] = useState(0);

  // 虚拟滚动下新行渲染后才会回填真实高度，总高度随之增长；贴底时跟随吸底，避免漂移
  const totalSize = virtualizer.getTotalSize();
  useEffect(() => {
    if (isAtBottom) scrollToBottom();
  }, [totalSize]);

  // 裁剪：贴底直接吸底；翻阅时按内容高度差回滚（双 rAF 等重挂载行完成测量）
  const lastDroppedRef = useRef(dropped);
  useEffect(() => {
    const previous = lastDroppedRef.current;
    lastDroppedRef.current = dropped;
    if (dropped <= previous) return;
    const container = scrollRef.current;
    const sizeBefore = virtualizer.getTotalSize();
    setListEpoch((epoch) => epoch + 1);
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (!container) return;
        if (isAtBottom) {
          container.scrollTo({ top: container.scrollHeight });
        } else {
          const delta = sizeBefore - virtualizer.getTotalSize();
          if (delta > 0) container.scrollTop = Math.max(0, container.scrollTop - delta);
        }
      }),
    );
  }, [dropped]);

  // 容器宽度变化才会改变换行/行高；高度变化（如拖分割栏、输入框撑高）交给虚拟器
  // 自身的滚动元素观察即可，不再重挂载所有可见行。
  const resizeObserverRef = useRef<ResizeObserver | null>(null);
  const lastWidthRef = useRef<number | null>(null);
  const resizeTimerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const attachContainerRef = useCallback(
    (node: HTMLDivElement | null) => {
      attachScrollRef(node);
      resizeObserverRef.current?.disconnect();
      resizeObserverRef.current = null;
      clearTimeout(resizeTimerRef.current);
      resizeTimerRef.current = undefined;
      lastWidthRef.current = null;
      if (!node) return;
      const observer = new ResizeObserver((entries) => {
        const entry = entries[entries.length - 1];
        if (!entry) return;
        const width = entry.contentRect.width;
        const previous = lastWidthRef.current;
        lastWidthRef.current = width;
        if (previous === null || Math.abs(width - previous) < 0.5) return;
        if (Date.now() < suppressResizeUntilRef.current) return;
        clearTimeout(resizeTimerRef.current);
        resizeTimerRef.current = setTimeout(
          () => setListEpoch((epoch) => epoch + 1),
          RESIZE_EPOCH_DEBOUNCE_MS,
        );
      });
      observer.observe(node);
      resizeObserverRef.current = observer;
    },
    [attachScrollRef, suppressResizeUntilRef],
  );
  useEffect(
    () => () => {
      resizeObserverRef.current?.disconnect();
      clearTimeout(resizeTimerRef.current);
    },
    [],
  );

  // 侧边吸附从收起栏展开/恢复：内容从旧尺寸上屏后滚到最新
  const lastScrollResetKeyRef = useRef(scrollResetKey);
  useEffect(() => {
    if (scrollResetKey === lastScrollResetKeyRef.current) return;
    lastScrollResetKeyRef.current = scrollResetKey;
    requestAnimationFrame(() => scrollToBottom());
  }, [scrollResetKey, scrollToBottom]);

  const handleContextMenu = useCallback(
    (event: React.MouseEvent<HTMLDivElement>) => {
      if (disableBlankContextMenu && !import.meta.env.DEV && event.target === event.currentTarget) {
        event.preventDefault();
      }
    },
    [disableBlankContextMenu],
  );

  return (
    <>
      <div
        ref={attachContainerRef}
        onScroll={checkAtBottom}
        onMouseDown={onBlankMouseDown}
        onContextMenu={disableBlankContextMenu ? handleContextMenu : undefined}
        className={`relative min-h-0 flex-1 overflow-y-auto ${scrollClassName}`}
        style={{ fontSize: `${fontSize}px` }}
      >
        {messages.length === 0 ? (
          <div className="danmaku-list-empty flex h-full items-center justify-center text-xs text-ink-muted select-none pointer-events-none">
            {emptyText}
          </div>
        ) : (
          <div
            key={listEpoch}
            className="pointer-events-none relative w-full"
            style={{ height: virtualizer.getTotalSize() }}
          >
            {virtualizer.getVirtualItems().map((virtualItem) => {
              const item = messages[virtualItem.index];
              return (
                <div
                  key={`${listEpoch}-${virtualItem.key}`}
                  data-index={virtualItem.index}
                  ref={virtualizer.measureElement}
                  className="absolute top-0 left-0 w-full"
                  style={{ transform: `translateY(${virtualItem.start}px)` }}
                >
                  {activityIcons ? (
                    <div className="danmaku-activity-row" title={describeActivity(item)}>
                      <ActivityActionIcon item={item} />
                      <div className="min-w-0 flex-1">
                        <DanmakuMessageItem
                          item={item}
                          fontSize={fontSize}
                          cachedEmotUrls={cachedEmotUrls}
                          onMention={onMention}
                        />
                      </div>
                    </div>
                  ) : (
                    <DanmakuMessageItem
                      item={item}
                      fontSize={fontSize}
                      cachedEmotUrls={cachedEmotUrls}
                      onMention={onMention}
                    />
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
      {!isAtBottom && (
        <button
          data-interactive=""
          onClick={scrollToBottom}
          className="absolute bottom-1.5 left-1/2 flex -translate-x-1/2 items-center justify-center rounded-full bg-black/30 px-2.5 py-1 text-white/85 backdrop-blur-sm transition hover:bg-black/45 hover:text-white dark:bg-white/15 dark:hover:bg-white/25"
        >
          <ChevronDown className="h-3.5 w-3.5" />
        </button>
      )}
    </>
  );
}
