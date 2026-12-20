import { useCallback, useEffect, useRef, useState } from "react";
import type { DanmakuMessage } from "@/types/danmaku";

function getMessageScrollKey(message: DanmakuMessage | undefined): string {
  return message ? `${message.roomId}-${message.id}-${message.timestamp}` : "";
}

/**
 * 消息列表自动贴底：
 * - 新消息到达且原本贴底时跟随到底部；
 * - 用户上翻查看历史时不打扰；
 * - 容器高度变化（输入框撑高、分割栏折叠）时若原本贴底则保持吸底。
 */
export function useAutoScroll(messages: DanmakuMessage[]) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [isAtBottom, setIsAtBottom] = useState(true);
  const isAtBottomRef = useRef(true);
  const msgCountRef = useRef(messages.length);
  const lastMessageKeyRef = useRef<string | null>(null);
  const resizeObserverRef = useRef<ResizeObserver | null>(null);

  // 回调 ref 同步维护 ResizeObserver：列表会随分割条折叠而卸载、恢复后重新挂载，
  // 一次性 effect 会漏掉后挂载的节点。列表可视区变矮时保持吸底——输入框随多行
  // 文字撑高会挤占上方列表的高度，而浏览器不会因为视口变小就调整 scrollTop
  // （scrollHeight 没变、也不触发 scroll 事件），原本贴底的最新一行会被下边缘
  // 裁掉半行。只有原本就贴底时才跟随，用户上翻查看历史时不打扰。
  const attachScrollRef = useCallback((node: HTMLDivElement | null) => {
    scrollRef.current = node;
    resizeObserverRef.current?.disconnect();
    resizeObserverRef.current = null;
    if (!node) return;
    const observer = new ResizeObserver(() => {
      if (!isAtBottomRef.current) return;
      node.scrollTop = node.scrollHeight;
    });
    observer.observe(node);
    resizeObserverRef.current = observer;
  }, []);

  useEffect(() => () => resizeObserverRef.current?.disconnect(), []);

  const checkAtBottom = useCallback(() => {
    const container = scrollRef.current;
    if (!container) return;
    const threshold = 80;
    const distanceFromBottom =
      container.scrollHeight - container.scrollTop - container.clientHeight;
    const atBottom = distanceFromBottom <= threshold;
    isAtBottomRef.current = atBottom;
    setIsAtBottom(atBottom);
  }, []);

  useEffect(() => {
    const prevCount = msgCountRef.current;
    const lastMessageKey = getMessageScrollKey(messages[messages.length - 1]);

    if (lastMessageKeyRef.current === null) {
      lastMessageKeyRef.current = lastMessageKey;
      msgCountRef.current = messages.length;
      return;
    }

    const hasNewTailMessage = lastMessageKey !== lastMessageKeyRef.current;

    if (!hasNewTailMessage && messages.length === prevCount) return;

    msgCountRef.current = messages.length;
    lastMessageKeyRef.current = lastMessageKey;

    if (!hasNewTailMessage || !isAtBottomRef.current) return;
    const container = scrollRef.current;
    if (!container) return;
    const behavior = messages.length - prevCount > 3 ? "instant" : "smooth";
    container.scrollTo({ top: container.scrollHeight, behavior });
  }, [messages]);

  const scrollToBottom = useCallback(() => {
    const container = scrollRef.current;
    if (!container) return;
    isAtBottomRef.current = true;
    setIsAtBottom(true);
    container.scrollTo({ top: container.scrollHeight, behavior: "instant" });
    // scrollTo 触发的 scroll 事件中 scrollHeight 可能还未更新，
    // 延迟一帧重新确认底部状态
    requestAnimationFrame(() => {
      isAtBottomRef.current = true;
      setIsAtBottom(true);
    });
  }, []);

  return { scrollRef, attachScrollRef, isAtBottom, checkAtBottom, scrollToBottom };
}
