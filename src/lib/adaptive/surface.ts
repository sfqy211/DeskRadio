import type { BackgroundFrame } from "./frame";

const textSelector = [
  ".danmaku-message:not(.danmaku-message-bubble)",
  ".video-timeline-line", ".video-timeline-heading", ".danmaku-window-titlebar > span",
  ".danmaku-activity-latest > span", ".danmaku-list-empty", ".video-window-empty > span",
  ".danmaku-window p:not(.text-white)",
].join(",");
const controlSelector = [
  ".danmaku-compose-field",
  ".danmaku-window-titlebar button", ".danmaku-window-audio button",
  ".danmaku-window-audio > span", ".danmaku-window-audio span[title]",
  ".danmaku-bg-panel button", ".video-window-input button", ".danmaku-window button.text-ink-muted",
].join(",");

interface Area {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

interface Target {
  element: HTMLElement;
  text: boolean;
  areas: Area[];
}

// 所有换行片段合并投票，整条消息始终只有一种字色。混合背景偏向白字，
// 只有亮底占明显多数才改用黑字。两个阈值之间保持原色以免闪烁。
function toneFor(target: Target, { columns, rows, lightness }: BackgroundFrame) {
  let bright = 0;
  let total = 0;
  for (const area of target.areas) {
    const left = Math.max(0, Math.floor(area.left * columns));
    const right = Math.min(columns, Math.ceil(area.right * columns));
    const top = Math.max(0, Math.floor(area.top * rows));
    const bottom = Math.min(rows, Math.ceil(area.bottom * rows));
    for (let y = top; y < bottom; y++) {
      for (let x = left; x < right; x++) {
        if (lightness[y * columns + x] >= 0.24) bright++;
        total++;
      }
    }
  }
  if (!total) return;
  const previous = target.element.dataset.localInk;
  const threshold = previous === "dark" ? 0.62 : previous === "light" ? 0.76 : 0.7;
  return bright / total >= threshold ? "dark" : "light";
}

/** 缓存文字范围。背景变化只计算字色；滚动、换行等布局变化才测量 DOM。 */
export function attachSurface(root: HTMLElement) {
  let current: BackgroundFrame | null = null;
  let targets: Target[] = [];
  let pending = 0;
  let moving = false;
  root.toggleAttribute("data-glass", true);
  root.toggleAttribute("data-reading-veil", true);

  function apply() {
    if (!current || moving) return;
    for (const target of targets) {
      const tone = toneFor(target, current);
      if (!tone) continue;
      const { element, text } = target;
      if (text) element.toggleAttribute("data-local-text", true);
      if (element.dataset.localInk !== tone) element.dataset.localInk = tone;
    }
  }

  function measure() {
    pending = 0;
    if (!current || moving) return;
    const bounds = root.getBoundingClientRect();
    if (!bounds.width || !bounds.height) return;
    targets = [];
    for (const element of root.querySelectorAll<HTMLElement>(textSelector + "," + controlSelector)) {
      if (element.closest(".panel-shell")) continue;
      const text = element.matches(textSelector);
      // 普通弹幕只统计有文字的区域，避免右侧大片留白干扰短句。
      // 输入框按起笔位置选色，避免分屏另一侧的亮度影响光标和提示文字。
      const field = element.classList.contains("danmaku-compose-field");
      const content = field ? element.querySelector("textarea") ?? element
        : text ? element.querySelector(".danmaku-message-content") ?? element : element;
      const areas = Array.from(content.getClientRects(), rect => ({
        left: (rect.left - bounds.left) / bounds.width,
        top: (rect.top - bounds.top) / bounds.height,
        right: ((field ? Math.min(rect.right, rect.left + 96) : rect.right) - bounds.left) / bounds.width,
        bottom: (rect.bottom - bounds.top) / bounds.height,
      }));
      if (areas.length) targets.push({ element, text, areas });
    }
    apply();
  }

  const schedule = () => { if (!pending && current && !moving) pending = requestAnimationFrame(measure); };
  const observer = new MutationObserver(changes => {
    if (changes.some(change => change.type !== "attributes" ||
      (change.target as Element).matches("[data-index], .video-window-timelines, textarea"))) schedule();
  });
  observer.observe(root, { childList: true, characterData: true, attributes: true, attributeFilter: ["style"], subtree: true });
  const resize = new ResizeObserver(schedule);
  resize.observe(root);
  root.addEventListener("scroll", schedule, true);

  return {
    suspend() {
      moving = true;
      root.toggleAttribute("data-reading-veil", true);
    },
    draw(frame: BackgroundFrame) {
      const remeasure = !current || moving;
      current = frame;
      moving = false;
      if (remeasure) measure();
      else apply();
      root.removeAttribute("data-reading-veil");
    },
    dispose() {
      observer.disconnect();
      resize.disconnect();
      root.removeEventListener("scroll", schedule, true);
      cancelAnimationFrame(pending);
      root.removeAttribute("data-glass");
      root.removeAttribute("data-reading-veil");
      root.querySelectorAll("[data-local-text]").forEach(el => el.removeAttribute("data-local-text"));
      root.querySelectorAll("[data-local-ink]").forEach(el => el.removeAttribute("data-local-ink"));
    },
  };
}
