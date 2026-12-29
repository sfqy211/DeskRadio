import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type MouseEvent,
  type Ref,
  type RefObject,
} from "react";
import { isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { tauriCommands, type FullscreenInputRect } from "@/lib/tauri";

const editorStyleProperties = [
  "fontFamily", "fontSize", "fontWeight", "fontStyle", "lineHeight", "letterSpacing",
  "color", "caretColor", "backgroundColor", "border", "borderRadius", "boxShadow", "textShadow",
  "padding", "textAlign", "direction", "whiteSpace", "overflowWrap",
] as const;

const EMPTY_HISTORY: readonly string[] = [];

function physicalClientRect(element: HTMLElement): FullscreenInputRect {
  const rect = element.getBoundingClientRect();
  const scale = window.devicePixelRatio;
  const x = Math.round(rect.left * scale);
  const y = Math.round(rect.top * scale);
  return {
    x, y,
    width: Math.round(rect.right * scale) - x,
    height: Math.round(rect.bottom * scale) - y,
  };
}

interface RemoteCaretBox {
  left: number;
  top: number;
  height: number;
  color: string;
}

/** 在来源窗口里按输入框相同排版测量远端光标的位置。 */
function measureRemoteCaret(
  element: HTMLInputElement | HTMLTextAreaElement,
  value: string,
  index: number,
): RemoteCaretBox | null {
  const computed = getComputedStyle(element);
  const box = element.getBoundingClientRect();
  const docZoom = Number(getComputedStyle(document.documentElement).zoom) || 1;
  const mirror = document.createElement("div");
  Object.assign(mirror.style, {
    position: "fixed",
    left: "-9999px",
    top: "0",
    visibility: "hidden",
    pointerEvents: "none",
    overflow: "hidden",
    boxSizing: "border-box",
    width: `${box.width / docZoom}px`,
    height: `${box.height / docZoom}px`,
    padding: computed.padding,
    fontFamily: computed.fontFamily,
    fontSize: computed.fontSize,
    fontWeight: computed.fontWeight,
    fontStyle: computed.fontStyle,
    lineHeight: computed.lineHeight,
    letterSpacing: computed.letterSpacing,
    textAlign: computed.textAlign,
    direction: computed.direction,
    whiteSpace: element instanceof HTMLTextAreaElement ? "pre-wrap" : "pre",
    overflowWrap: element instanceof HTMLTextAreaElement ? computed.overflowWrap : "normal",
    wordBreak: computed.wordBreak,
    tabSize: computed.tabSize,
  });
  const safeIndex = Math.max(0, Math.min(index, value.length));
  const before = document.createTextNode(value.slice(0, safeIndex));
  const marker = document.createElement("span");
  marker.textContent = "​";
  mirror.append(before, marker);
  document.body.appendChild(mirror);
  const mirrorRect = mirror.getBoundingClientRect();
  const markerRect = marker.getBoundingClientRect();
  document.body.removeChild(mirror);
  const cssZoom = Number(computed.zoom) || 1;
  const scale = Number.isFinite(cssZoom) && cssZoom > 0 ? cssZoom : 1;
  const visualLeft = box.left + (markerRect.left - mirrorRect.left) - element.scrollLeft * scale;
  const visualTop = box.top + (markerRect.top - mirrorRect.top) - element.scrollTop * scale;
  const visualHeight = markerRect.height || parseFloat(computed.lineHeight) || parseFloat(computed.fontSize) * 1.2;
  return {
    left: visualLeft / docZoom,
    top: visualTop / docZoom,
    height: visualHeight / docZoom,
    color: computed.caretColor,
  };
}

/** 两种弹幕窗口共用输入法保护和长度限制，发送目标由调用方决定。 */
export function DanmakuInput({
  value,
  onChange,
  onSend,
  maxLength,
  multiline = false,
  fullscreenSessionKey,
  fullscreenSubmit,
  onFullscreenInputActiveChange,
  onCancel,
  editorRef,
  autoResize = true,
  history = EMPTY_HISTORY,
  ...props
}: {
  value: string;
  onChange: (value: string) => void;
  onSend: (value: string) => void;
  maxLength: number;
  multiline?: boolean;
  fullscreenSessionKey?: string;
  fullscreenSubmit?: { button: RefObject<HTMLButtonElement | null>; label: string };
  onFullscreenInputActiveChange?: (active: boolean) => void;
  onCancel?: () => void;
  editorRef?: Ref<HTMLInputElement | HTMLTextAreaElement>;
  autoResize?: boolean;
  /** 本次房间会话内成功发送过的文字（旧→新），供 Alt+↑ / Alt+↓ 回溯。 */
  history?: readonly string[];
  disabled?: boolean;
  placeholder?: string;
  className?: string;
  style?: CSSProperties;
  "aria-label": string;
}) {
  const composing = useRef(false);
  const compositionEndedAt = useRef(0);
  const editor = useRef<HTMLInputElement | HTMLTextAreaElement | null>(null);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const historyIndex = useRef(-1);
  const historyDraft = useRef("");
  const historyValue = useRef<string | null>(null);
  const pendingCaret = useRef(false);
  const [remoteCaret, setRemoteCaret] = useState<{ index: number; scrollTop: number; scrollLeft: number } | null>(null);
  const [caretBox, setCaretBox] = useState<RemoteCaretBox | null>(null);
  const fullscreenAvailable = fullscreenSessionKey !== undefined && isTauri() && /Windows NT/.test(navigator.userAgent);
  const pendingFullscreenInput = useRef<(() => void) | null>(null);
  const pendingFullscreenElement = useRef<HTMLInputElement | HTMLTextAreaElement | null>(null);
  const probingFullscreen = useRef(false);
  const resizeTextareaRef = useRef<() => void>(() => {});
  const callbacks = useRef({ onChange, onSend, onFullscreenInputActiveChange });
  useLayoutEffect(() => {
    callbacks.current = { onChange, onSend, onFullscreenInputActiveChange };
  }, [onChange, onSend, onFullscreenInputActiveChange]);

  // 全屏输入层只捕获键盘，可见文字/光标仍在原输入框；这里接收实时草稿、滚动与选区。
  useEffect(() => {
    if (!fullscreenAvailable) return;
    let disposed = false;
    let unlisten: UnlistenFn | null = null;
    void listen<{
      text: string;
      scrollTop?: number;
      scrollLeft?: number;
      selectionStart?: number;
      selectionEnd?: number;
    }>("fullscreen-input-draft", (event) => {
      if (!pendingFullscreenInput.current) return;
      const {
        text,
        scrollTop = 0,
        scrollLeft = 0,
        selectionStart = text.length,
        selectionEnd = text.length,
      } = event.payload;
      callbacks.current.onChange(text);
      const caretIndex = selectionStart === selectionEnd ? selectionStart : selectionEnd;
      setRemoteCaret({ index: caretIndex, scrollTop, scrollLeft });
    }).then((fn) => {
      if (disposed) void fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      if (unlisten) void unlisten();
    };
  }, [fullscreenAvailable]);

  useLayoutEffect(() => {
    if (!remoteCaret) {
      setCaretBox(null);
      return;
    }
    const element = editor.current;
    if (!element) return;
    element.scrollTop = remoteCaret.scrollTop;
    element.scrollLeft = remoteCaret.scrollLeft;
    setCaretBox(measureRemoteCaret(element, value, remoteCaret.index));
  }, [remoteCaret, value]);

  // 切换账号、直播间/视频或禁用输入框时作废旧会话。
  // 注意不能依赖 value：全屏输入层会持续把草稿同步回这里，改变 value 不能取消会话。
  useLayoutEffect(() => {
    return () => {
      const restore = pendingFullscreenInput.current;
      if (!restore) return;
      pendingFullscreenInput.current = null;
      restore();
      void tauriCommands.fullscreenInput.cancel().catch(() => {});
    };
  }, [fullscreenSessionKey, props.disabled]);

  const startFullscreenInput = async (event: MouseEvent<HTMLInputElement | HTMLTextAreaElement>) => {
    // WebView2 的 DOM 在后台小窗收到鼠标事件时也可能报告有焦点；由原生层判断前台窗口。
    if (!fullscreenAvailable || props.disabled || event.button !== 0) return;
    if (pendingFullscreenInput.current || probingFullscreen.current) {
      event.preventDefault();
      return;
    }
    const element = event.currentTarget;
    const rect = physicalClientRect(element);
    const submitButton = fullscreenSubmit?.button.current;
    const submit = submitButton && fullscreenSubmit
      ? { rect: physicalClientRect(submitButton), label: fullscreenSubmit.label }
      : undefined;
    const computed = getComputedStyle(element);
    const style: Record<string, string> = {};
    for (const property of editorStyleProperties) style[property] = computed[property];
    style.zoom = getComputedStyle(document.documentElement).zoom;
    style.placeholderColor = getComputedStyle(element, "::placeholder").color;
    const request = {
      rect,
      scale: window.devicePixelRatio,
      submit,
      text: element.value,
      maxLength,
      multiline,
      label: props["aria-label"],
      placeholder: props.placeholder,
      style,
      history: history.length > 0 ? [...history] : undefined,
    };

    // 先做无副作用的原生预检：普通桌面不隐藏输入框，也无需创建全屏输入层。
    probingFullscreen.current = true;
    let available = false;
    try {
      available = await tauriCommands.fullscreenInput.canBegin(request).catch(() => false);
    } finally {
      probingFullscreen.current = false;
    }
    if (!element.isConnected || element.disabled || pendingFullscreenInput.current) return;
    if (!available) {
      // 普通桌面：窗口是非激活样式且这里绕过了通用聚焦逻辑，必须显式把焦点拿回来，
      // 否则键盘输入会继续落到之前聚焦的其它应用输入框里。
      await getCurrentWindow().setFocus().catch(() => {});
      if (element.isConnected && !element.disabled && document.activeElement !== element) element.focus();
      return;
    }

    const restore = () => {
      pendingFullscreenElement.current = null;
      setRemoteCaret(null);
      setCaretBox(null);
      callbacks.current.onFullscreenInputActiveChange?.(false);
    };
    pendingFullscreenInput.current = restore;
    pendingFullscreenElement.current = element;
    callbacks.current.onFullscreenInputActiveChange?.(true);

    const result = await tauriCommands.fullscreenInput.begin(request).catch(() => null);
    if (pendingFullscreenInput.current !== restore || !element.isConnected) return;
    pendingFullscreenInput.current = null;
    restore();
    if (result === null) {
      requestAnimationFrame(() => resizeTextareaRef.current());
      await getCurrentWindow().setFocus().catch(() => {});
      if (element.isConnected && !element.disabled && document.activeElement !== element) element.focus();
      return;
    }
    const text = result.text.slice(0, maxLength);
    callbacks.current.onChange(text);
    requestAnimationFrame(() => resizeTextareaRef.current());
    if (result.send) callbacks.current.onSend(text);
  };

  const bindEditor = useCallback((element: HTMLInputElement | HTMLTextAreaElement | null) => {
    editor.current = element;
    textarea.current = element instanceof HTMLTextAreaElement ? element : null;
    if (typeof editorRef === "function") editorRef(element);
    else if (editorRef) editorRef.current = element;
  }, [editorRef]);

  // 多行自适应高度：空内容完全交给 CSS（单行高度 + min-height），有内容才按
  // scrollHeight 撑高。不能无条件写死 px 高度——窗口是"隐藏创建 → show"的，
  // 隐藏态或字体未就绪的首帧 scrollHeight 在部分环境（不同 WebView2/DPI）会失真，
  // 把输入框撑高；原先只在 value 变化时测量，首屏失真后要输入一个字才会重算。
  const resizeTextarea = useCallback(() => {
    const el = textarea.current;
    if (!el || !autoResize) return;
    // 全屏输入层激活期间两边保持同一固定高度，由滚动同步跟随光标
    if (pendingFullscreenInput.current) return;
    if (!el.value) {
      el.style.height = "";
      return;
    }
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 120)}px`;
  }, [autoResize]);
  resizeTextareaRef.current = resizeTextarea;

  useEffect(() => {
    resizeTextarea();
  }, [value, resizeTextarea]);

  // 切换房间/账号、发送成功后列表或外部替换草稿，退出历史回溯状态
  useEffect(() => {
    historyIndex.current = -1;
    historyDraft.current = "";
    historyValue.current = null;
    pendingCaret.current = false;
  }, [history, fullscreenSessionKey]);

  useEffect(() => {
    if (historyIndex.current === -1 || historyValue.current === null) return;
    if (value !== historyValue.current) {
      historyIndex.current = -1;
      historyDraft.current = "";
      historyValue.current = null;
    }
  }, [value]);

  useLayoutEffect(() => {
    if (!pendingCaret.current) return;
    const element = editor.current;
    if (!element) return;
    pendingCaret.current = false;
    const end = element.value.length;
    element.setSelectionRange(end, end);
  }, [value]);

  // 窗口从隐藏变为可见、字体加载完成、窗口宽度变化时重测一次，
  // 兜住首帧测量失真的场景（单行 input 没有自适应高度，不需要）
  useEffect(() => {
    if (!multiline || !autoResize) return;
    const onVisibility = () => {
      if (document.visibilityState === "visible") resizeTextarea();
    };
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("resize", resizeTextarea);
    void document.fonts?.ready.then(resizeTextarea);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("resize", resizeTextarea);
    };
  }, [autoResize, multiline, resizeTextarea]);

  const applyHistoryValue = (
    element: HTMLInputElement | HTMLTextAreaElement,
    next: string,
  ) => {
    historyValue.current = next;
    if (next === element.value) {
      pendingCaret.current = false;
      const end = element.value.length;
      element.setSelectionRange(end, end);
      return;
    }
    pendingCaret.current = true;
    callbacks.current.onChange(next);
  };

  // 返回 true 表示这次按键用于历史回溯（调用方 preventDefault）。
  const navigateHistory = (
    element: HTMLInputElement | HTMLTextAreaElement,
    direction: -1 | 1,
  ): boolean => {
    if (history.length === 0) return false;
    if (historyIndex.current === -1) {
      if (direction > 0) return false;
      historyDraft.current = element.value;
      historyIndex.current = history.length - 1;
      applyHistoryValue(element, history[historyIndex.current]);
      return true;
    }
    const nextIndex = historyIndex.current + direction;
    if (nextIndex < 0) return true;
    if (nextIndex >= history.length) {
      historyIndex.current = -1;
      const draft = historyDraft.current;
      historyDraft.current = "";
      applyHistoryValue(element, draft);
      return true;
    }
    historyIndex.current = nextIndex;
    applyHistoryValue(element, history[nextIndex]);
    return true;
  };

  const onKeyDown = (
    event: KeyboardEvent<HTMLInputElement | HTMLTextAreaElement>,
  ) => {
    if (
      composing.current ||
      event.nativeEvent.isComposing ||
      event.nativeEvent.keyCode === 229
    )
      return;
    if (event.key === "Escape" && onCancel) {
      event.preventDefault();
      onCancel();
      return;
    }
    if (
      (event.key === "ArrowUp" || event.key === "ArrowDown") &&
      event.altKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.shiftKey
    ) {
      if (navigateHistory(event.currentTarget, event.key === "ArrowUp" ? -1 : 1)) {
        event.preventDefault();
      }
      return;
    }
    if (event.key !== "Enter" || (multiline && event.shiftKey)) return;
    event.preventDefault();
    if (event.repeat) return;
    if (Date.now() - compositionEndedAt.current < 80) return;
    onSend(event.currentTarget.value);
  };
  const inputProps = {
    ...props,
    value,
    "data-fullscreen-input": fullscreenAvailable ? "" : undefined,
    onMouseDown: (event: MouseEvent<HTMLInputElement | HTMLTextAreaElement>) => { void startFullscreenInput(event); },
    onChange: (
      event: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>,
    ) => {
      const next = composing.current
        ? event.target.value
        : event.target.value.slice(0, maxLength);
      if (historyIndex.current !== -1) historyValue.current = next;
      callbacks.current.onChange(next);
    },
    onCompositionStart: () => {
      composing.current = true;
    },
    onCompositionEnd: (
      event: React.CompositionEvent<HTMLInputElement | HTMLTextAreaElement>,
    ) => {
      composing.current = false;
      compositionEndedAt.current = Date.now();
      onChange(event.currentTarget.value.slice(0, maxLength));
    },
    onKeyDown,
  };
  return (
    <>
      {multiline ? (
        <textarea {...inputProps} ref={bindEditor} rows={1} />
      ) : (
        <input {...inputProps} ref={bindEditor} type="text" />
      )}
      {remoteCaret && caretBox && (
        <span
          aria-hidden="true"
          className="danmaku-remote-caret"
          style={{
            left: caretBox.left,
            top: caretBox.top,
            height: caretBox.height,
            backgroundColor: caretBox.color,
          }}
        />
      )}
    </>
  );
}
