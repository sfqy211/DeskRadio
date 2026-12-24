import { INK_SCALE, type BackgroundFrame } from "./frame";

const textSelector = [
  ".danmaku-message:not(.danmaku-message-bubble)",
  ".video-timeline-line > span", ".video-timeline-heading", ".danmaku-window-titlebar > span",
  ".danmaku-activity-latest > span", ".danmaku-list-empty", ".video-window-empty > span",
  ".danmaku-window p:not(.text-white)",
].join(",");
const controlSelector = [
  ".danmaku-window-titlebar button", ".danmaku-window-audio button",
  ".danmaku-window-audio > span", ".danmaku-window-audio span[title]",
  ".danmaku-bg-panel button", ".video-window-input button", ".danmaku-window button.text-ink-muted",
].join(",");

interface Control {
  element: HTMLElement;
  x: number;
  y: number;
}

/** 将两个更新源分开：底图变化不测量 DOM，滚动和布局变化不重新生成字色图。 */
export function attachSurface(canvas: HTMLCanvasElement) {
  const root = canvas.parentElement!;
  const ctx = canvas.getContext("2d")!;
  let current: BackgroundFrame | null = null;
  let controls: Control[] = [];
  let pending = 0;
  const style = document.createElement("style");
  document.head.appendChild(style);
  style.sheet!.insertRule(".danmaku-window[data-spatial] [data-local-text] {}");
  const inkRule = (style.sheet!.cssRules[0] as CSSStyleRule).style;

  function updateControls(frame: BackgroundFrame) {
    const width = frame.columns * INK_SCALE, height = frame.rows * INK_SCALE;
    for (const { element, x, y } of controls) {
      const col = Math.min(width - 1, Math.max(0, Math.floor(x * width)));
      const row = Math.min(height - 1, Math.max(0, Math.floor(y * height)));
      const tone = frame.mask[row * width + col] ? "light" : "dark";
      if (element.dataset.localInk !== tone) element.dataset.localInk = tone;
    }
  }

  function measure() {
    pending = 0;
    if (!current) return;
    const bounds = root.getBoundingClientRect();
    if (!bounds.width || !bounds.height) return;
    // 虚拟列表的 transform 会改变 fixed 背景的参考点，按行的窗口坐标对齐。
    const elements = root.querySelectorAll<HTMLElement>(textSelector + "," + controlSelector);
    const positions = Array.from(elements, element => ({ element, rect: element.getBoundingClientRect() }));
    root.style.setProperty("--local-size", `${bounds.width}px ${bounds.height}px`);
    controls = [];
    for (const { element, rect } of positions) {
      if (element.closest(".panel-shell")) continue;
      const x = rect.left - bounds.left;
      const y = rect.top - bounds.top;
      if (element.matches(textSelector)) {
        element.toggleAttribute("data-local-text", true);
        element.style.setProperty("--local-position", `${-x}px ${-y}px`);
      } else {
        controls.push({ element, x: (x + rect.width / 2) / bounds.width, y: (y + rect.height / 2) / bounds.height });
      }
    }
    updateControls(current);
  }

  const schedule = () => { if (!pending && current) pending = requestAnimationFrame(measure); };
  const observer = new MutationObserver(changes => {
    // 行高重测、分隔栏拖动都会改变文字位置，忽略自身写入的定位变量。
    if (changes.some(change => change.type === "childList" ||
      (change.target as Element).matches("[data-index], .video-window-timelines, textarea"))) schedule();
  });
  observer.observe(root, { childList: true, attributes: true, attributeFilter: ["style"], subtree: true });
  const resize = new ResizeObserver(schedule);
  resize.observe(root);
  root.addEventListener("scroll", schedule, true);

  return {
    draw(frame: BackgroundFrame) {
      if (canvas.width !== frame.columns) canvas.width = frame.columns;
      if (canvas.height !== frame.rows) canvas.height = frame.rows;
      ctx.putImageData(new ImageData(frame.rgba, frame.columns, frame.rows), 0, 0);
      // 避免把大块位图作为整棵 DOM 继承的 CSS 变量反复下发。
      if (frame.ink !== current?.ink) inkRule.backgroundImage = frame.ink;
      const first = !current;
      current = frame;
      if (first) {
        root.toggleAttribute("data-spatial", true);
        measure();
      } else {
        updateControls(frame);
      }
    },
    dispose() {
      observer.disconnect();
      resize.disconnect();
      root.removeEventListener("scroll", schedule, true);
      cancelAnimationFrame(pending);
      style.remove();
      root.removeAttribute("data-spatial");
      root.style.removeProperty("--local-size");
      root.querySelectorAll<HTMLElement>("[data-local-text]").forEach(el => {
        el.removeAttribute("data-local-text");
        el.style.removeProperty("--local-position");
      });
      root.querySelectorAll("[data-local-ink]").forEach(el => el.removeAttribute("data-local-ink"));
    },
  };
}
