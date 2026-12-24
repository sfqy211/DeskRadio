import type { BackgroundGrid, BackgroundTheme } from "../background-theme";
import { createFrameProcessor, type BackgroundFrame } from "./frame";

interface BackgroundPort {
  sample: () => Promise<BackgroundGrid | null>;
  onTheme: (theme: BackgroundTheme) => void;
  onFrame: (frame: BackgroundFrame) => void;
}

// 每个弹幕窗拥有独立的采样周期。上一帧完成后才安排下一次，慢机器不会堆积旧帧。
export function startBackgroundRuntime({ sample, onTheme, onFrame }: BackgroundPort) {
  let stopped = false;
  let busy = false;
  let timer = 0;
  let unchanged = 0;
  let failures = 0;
  let started = 0;
  let fastUntil = 0;
  let palette: BackgroundTheme | undefined;
  let lastThemeAt = 0;
  let latest: BackgroundTheme | undefined;
  let worker: Worker | undefined;
  let attemptedWorker = false;
  let pending: BackgroundGrid | undefined;
  const fallback = createFrameProcessor();

  function schedule(interval: number) {
    busy = false;
    if (stopped || document.hidden) return;
    window.clearTimeout(timer);
    timer = window.setTimeout(tick, Math.max(0, interval - (performance.now() - started)));
  }

  function consume(frame: BackgroundFrame | null) {
    pending = undefined;
    if (stopped) return;
    failures = 0;
    if (frame) latest = frame.theme;
    const now = performance.now();
    if (latest) {
      const previous = palette?.color;
      const delta = previous ? Math.max(...latest.color.map((v, i) => Math.abs(v - previous[i]))) : 255;
      // 普通帧只画底图。大幅换色、明暗翻转立即切换，菜单细微变化合并到低频更新。
      if (!palette || latest.mode !== palette.mode || delta >= 28 || (delta > 3 && now - lastThemeAt >= 1200)) {
        palette = latest;
        lastThemeAt = now;
        onTheme(latest);
      }
    }
    if (frame) {
      if (frame.largeChange) fastUntil = now + 450;
      onFrame(frame);
      unchanged = 0;
    } else {
      unchanged++;
    }
    // 静止时逐渐退到 2Hz。保留约 1 秒快速响应期，避免鼠标拖动时出现明显延迟。
    schedule(unchanged >= 6 ? 500 : performance.now() < fastUntil ? 120 : 200);
  }

  function useFallback() {
    worker?.terminate();
    worker = undefined;
    if (pending && !stopped) consume(fallback(pending));
  }

  function process(sample: BackgroundGrid) {
    pending = sample;
    if (!attemptedWorker) {
      attemptedWorker = true;
      try {
        worker = new Worker(new URL("./frame.worker.ts", import.meta.url), { type: "module" });
        worker.onmessage = ({ data }: MessageEvent<BackgroundFrame | null>) => consume(data);
        worker.onerror = worker.onmessageerror = useFallback;
      } catch {
        return useFallback();
      }
    }
    if (!worker) return useFallback();
    worker.postMessage(sample);
  }

  async function tick() {
    if (stopped || busy || document.hidden) return;
    busy = true;
    started = performance.now();
    try {
      const grid = await sample();
      if (stopped) return;
      if (grid) {
        process(grid);
        return;
      }
    } catch {
      // 采样失败保留上一帧，连续失败时允许原生控件释放并重建。
    }
    schedule(++failures >= 5 ? 1600 : 200);
  }

  function wake() {
    fastUntil = performance.now() + 1000;
    unchanged = 0;
    window.clearTimeout(timer);
    if (!document.hidden && !busy) schedule(120);
  }

  document.addEventListener("visibilitychange", wake);
  window.addEventListener("resize", wake);
  wake();
  function stop() {
    stopped = true;
    window.clearTimeout(timer);
    worker?.terminate();
    document.removeEventListener("visibilitychange", wake);
    window.removeEventListener("resize", wake);
  }

  return { wake, stop };
}
