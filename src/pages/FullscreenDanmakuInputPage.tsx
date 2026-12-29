import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { DanmakuInput } from "@/components/danmaku/DanmakuInput";
import { tauriCommands, type FullscreenInputRect, type FullscreenInputSession } from "@/lib/tauri";

declare global {
  interface Window {
    __BILIDANMU_FULLSCREEN_INPUT__?: FullscreenInputSession;
  }
}

function positionStyle(rect: FullscreenInputRect, scale: number): CSSProperties {
  return {
    // 固定在视口上，页面即便被意外滚动也不会把输入框带偏
    position: "fixed",
    left: rect.x / scale,
    top: rect.y / scale,
    width: rect.width / scale,
    height: rect.height / scale,
  };
}

const EMPTY_HISTORY: string[] = [];

export function FullscreenDanmakuInputPage({ session }: { session: FullscreenInputSession }) {
  const { id, input, position, submitPosition } = session;
  const [text, setText] = useState(input.text);
  // 输入层窗口创建后会先移到目标显示器再加载页面，来源窗口的 DPI 就是最终 DPI；
  // 固定使用它排版，避免 focus/resize 期间读到过渡值导致输入框位置闪动。
  const [scale] = useState(() =>
    input.scale && input.scale > 0 ? input.scale : window.devicePixelRatio,
  );
  const draft = useRef(input.text);
  const editor = useRef<HTMLInputElement | HTMLTextAreaElement>(null);
  const composing = useRef(false);
  const finished = useRef(false);

  const finish = useCallback((value: string, send: boolean) => {
    if (finished.current) return;
    finished.current = true;
    void tauriCommands.fullscreenInput.finish(id, { text: value.slice(0, input.maxLength), send })
      .catch(() => { finished.current = false; });
  }, [id, input.maxLength]);

  // 可见文字和光标始终留在来源弹幕窗；这里只同步当前草稿、滚动和选区。
  useEffect(() => {
    const element = editor.current;
    if (!element) return;
    let last = "";
    const pushDraft = () => {
      const draftState = {
        text: draft.current,
        scrollTop: Math.max(0, Math.round(element.scrollTop)),
        scrollLeft: Math.max(0, Math.round(element.scrollLeft)),
        selectionStart: element.selectionStart ?? element.value.length,
        selectionEnd: element.selectionEnd ?? element.value.length,
      };
      const key = JSON.stringify(draftState);
      if (key === last) return;
      last = key;
      void tauriCommands.fullscreenInput.updateDraft(id, draftState).catch(() => {});
    };
    pushDraft();
    element.addEventListener("scroll", pushDraft);
    element.addEventListener("select", pushDraft);
    document.addEventListener("selectionchange", pushDraft);
    return () => {
      element.removeEventListener("scroll", pushDraft);
      element.removeEventListener("select", pushDraft);
      document.removeEventListener("selectionchange", pushDraft);
    };
  }, [id, text]);

  useLayoutEffect(() => {
    const element = editor.current;
    if (!element) return;
    let hadFocus = document.hasFocus();
    const keepInPlace = () => {
      if (window.scrollX !== 0 || window.scrollY !== 0) window.scrollTo(0, 0);
    };
    const onFocus = () => {
      hadFocus = true;
      keepInPlace();
      element.focus({ preventScroll: true });
    };
    const onBlur = () => {
      if (hadFocus) finish(draft.current, false);
    };
    const onCompositionStart = () => { composing.current = true; };
    const onCompositionEnd = () => { composing.current = false; };
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onBlur);
    window.addEventListener("resize", keepInPlace);
    element.addEventListener("compositionstart", onCompositionStart);
    element.addEventListener("compositionend", onCompositionEnd);
    keepInPlace();
    element.focus({ preventScroll: true });
    element.setSelectionRange(element.value.length, element.value.length);
    void tauriCommands.fullscreenInput.ready(id).catch(() => {});
    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("resize", keepInPlace);
      element.removeEventListener("compositionstart", onCompositionStart);
      element.removeEventListener("compositionend", onCompositionEnd);
    };
  }, [finish, id]);

  const { zoom, placeholderColor: _placeholderColor, ...computed } = input.style;
  const sourceZoom = Number(zoom) || 1;
  const send = (value: string) => {
    if (!composing.current && value.trim()) finish(value, true);
  };
  return (
    <>
      <style>{`
        .fullscreen-danmaku-editor::placeholder { color: transparent !important; }
        .fullscreen-danmaku-editor::selection { background: transparent; color: transparent; }
      `}</style>
      <div style={positionStyle(position, scale)}>
        <DanmakuInput
          editorRef={editor}
          autoResize={false}
          className="fullscreen-danmaku-editor"
          style={{ ...computed, zoom: sourceZoom,
            // 文字、占位符和光标都留在来源弹幕窗显示，这里只保留透明输入区域
            color: "transparent", caretColor: "transparent", textShadow: "none", WebkitTextFillColor: "transparent",
            width: position.width / (scale * sourceZoom), height: position.height / (scale * sourceZoom),
            display: "block", boxSizing: "border-box", margin: 0,
            outline: "none", resize: "none" } as CSSProperties}
          aria-label={input.label}
          placeholder={input.placeholder}
          maxLength={input.maxLength}
          multiline={input.multiline}
          history={input.history ?? EMPTY_HISTORY}
          value={text}
          onChange={(value) => {
            draft.current = value;
            setText(value);
          }}
          onSend={send}
          onCancel={() => finish(draft.current, false)}
        />
      </div>
      {submitPosition && input.submit && (
        <button
          type="button"
          aria-label={input.submit.label}
          tabIndex={-1}
          style={{ ...positionStyle(submitPosition, scale), opacity: 0, cursor: "pointer" }}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => send(editor.current?.value ?? draft.current)}
        />
      )}
    </>
  );
}
