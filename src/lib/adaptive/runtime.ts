import type { BackgroundGrid, BackgroundTheme } from "../background-theme";
import { createFrameProcessor, type BackgroundFrame } from "./frame";

interface BackgroundPort {
  sample: () => Promise<BackgroundGrid | null>;
  onTheme: (theme: BackgroundTheme) => void;
  onFrame: (frame: BackgroundFrame) => void;
  onMoving: () => void;
  onSceneChange: () => void;
}

// 同时最多处理一份采样。只把亮度网格交给界面，毛玻璃的更新与采样周期无关。
export function startBackgroundRuntime({ sample, onTheme, onFrame, onMoving, onSceneChange }: BackgroundPort) {
  let stopped = false;
  let timer = 0;
  let settling = 0;
  let refresh = 0;
  let lastRefresh = -Infinity;
  let generation = 0;
  let busy = false;
  let unchanged = 0;
  let failures = 0;
  let palette: BackgroundTheme | undefined;
  let lastThemeAt = 0;
  let latest: BackgroundTheme | undefined;
  let worker: Worker | undefined;
  let attemptedWorker = false;
  let pending: { grid: BackgroundGrid; resolve: (frame: BackgroundFrame | null) => void } | undefined;
  let fallback = createFrameProcessor();

  function useFallback() {
    worker?.terminate();
    worker = undefined;
    if (pending) {
      pending.resolve(stopped ? null : fallback(pending.grid));
      pending = undefined;
    }
  }

  function process(grid: BackgroundGrid) {
    if (!attemptedWorker) {
      attemptedWorker = true;
      try {
        worker = new Worker(new URL("./frame.worker.ts", import.meta.url), { type: "module" });
        worker.onmessage = ({ data }: MessageEvent<BackgroundFrame | null>) => {
          pending?.resolve(data);
          pending = undefined;
        };
        worker.onerror = worker.onmessageerror = useFallback;
      } catch {
        useFallback();
      }
    }
    if (!worker) return fallback(grid);
    return new Promise<BackgroundFrame | null>(resolve => {
      pending = { grid, resolve };
      worker!.postMessage(grid);
    });
  }

  function consume(frame: BackgroundFrame | null) {
    failures = 0;
    if (latest && frame?.largeChange) {
      // 合并连续换景；底图仍由系统实时合成，移动期间不重置材质。
      window.clearTimeout(refresh);
      // 连续剪辑时每秒至多重置一次，并保证最终画面也会刷新。
      refresh = window.setTimeout(() => {
        lastRefresh = performance.now();
        onSceneChange();
      }, Math.max(180, 1000 - (performance.now() - lastRefresh)));
    }
    if (frame) latest = frame.theme;
    const now = performance.now();
    if (latest) {
      const previous = palette?.color;
      const delta = previous ? Math.max(...latest.color.map((v, i) => Math.abs(v - previous[i]))) : 255;
      if (!palette || latest.mode !== palette.mode || delta >= 28 || (delta > 3 && now - lastThemeAt >= 1200)) {
        palette = latest;
        lastThemeAt = now;
        onTheme(latest);
      }
    }
    if (frame) onFrame(frame);
    unchanged = frame ? 0 : unchanged + 1;
    return unchanged >= 6 ? 500 : frame?.largeChange ? 120 : 200;
  }

  async function tick() {
    if (stopped || busy || settling || document.hidden) return;
    busy = true;
    const id = generation;
    let delay = 200;
    try {
      const grid = await sample();
      if (stopped || id !== generation) return;
      if (!grid) {
        failures++;
        return;
      }
      const frame = await process(grid);
      if (!stopped && id === generation) delay = consume(frame);
    } catch {
      failures++;
    } finally {
      busy = false;
      if (!stopped && !settling && !document.hidden) {
        timer = window.setTimeout(tick, id !== generation ? 0 : failures >= 5 ? 1600 : delay);
      }
    }
  }

  // 移动时丢弃在途旧帧，避免拿上个位置的亮度决定当前字色。
  function moved() {
    if (stopped) return;
    if (!settling) {
      generation++;
      window.clearTimeout(timer);
      window.clearTimeout(refresh);
      onMoving();
    }
    window.clearTimeout(settling);
    settling = window.setTimeout(resume, 100);
  }

  function resume() {
    if (stopped) return;
    generation++;
    window.clearTimeout(timer);
    window.clearTimeout(refresh);
    window.clearTimeout(settling);
    settling = 0;
    if (document.hidden) return;
    unchanged = failures = 0;
    // 停稳后第一帧不与旧位置做时间平滑。
    worker?.postMessage(null);
    fallback = createFrameProcessor();
    palette = latest = undefined;
    void tick();
  }

  document.addEventListener("visibilitychange", resume);
  window.addEventListener("resize", moved);
  void tick();

  function stop() {
    stopped = true;
    window.clearTimeout(timer);
    window.clearTimeout(refresh);
    window.clearTimeout(settling);
    useFallback();
    document.removeEventListener("visibilitychange", resume);
    window.removeEventListener("resize", moved);
  }

  return { moved, stop };
}
