import type { BackgroundGrid, BackgroundTheme } from "../background-theme";
import { createFrameProcessor, type BackgroundFrame } from "./frame";

interface BackgroundPort {
  sample: () => Promise<BackgroundGrid | null>;
  onTheme: (theme: BackgroundTheme) => void;
  onSceneChange: () => void;
}

// 同时最多处理一份采样。只把整窗配色交给界面，毛玻璃的更新与采样周期无关。
export function startBackgroundRuntime({ sample, onTheme, onSceneChange }: BackgroundPort) {
  let stopped = false;
  let timer = 0;
  let movingUntil = 0;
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
    if (latest && frame?.largeChange && performance.now() >= movingUntil) {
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
    unchanged = frame ? 0 : unchanged + 1;
    // 原生玻璃会立即显示新的桌面，静止时也不能让旧字色停留半秒。
    return unchanged >= 6 ? 150 : frame?.largeChange ? 80 : 120;
  }

  async function tick() {
    if (stopped || busy || document.hidden) return;
    const started = performance.now();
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
      if (!stopped && !document.hidden) {
        // 移动时按采样开始时间限速，慢帧不排队。停稳后再取一次最终位置。
        if (id !== generation) delay = 0;
        else if (failures >= 5) delay = 1600;
        else if (started < movingUntil) delay = Math.max(0, 1000 / 60 - (performance.now() - started));
        timer = window.setTimeout(tick, delay);
      }
    }
  }

  // 整段拖动共用同一个采样循环。只在起步时唤醒，连续移动不打断在途帧。
  function moved() {
    if (stopped || document.hidden) return;
    const now = performance.now();
    const moving = now < movingUntil;
    movingUntil = now + 100;
    if (moving) return;
    // 起步时未返回的静止采样属于旧位置，丢弃它并立即取新位置。
    generation++;
    window.clearTimeout(refresh);
    window.clearTimeout(timer);
    unchanged = failures = 0;
    void tick();
  }

  function resume() {
    if (stopped) return;
    generation++;
    window.clearTimeout(timer);
    window.clearTimeout(refresh);
    movingUntil = 0;
    if (document.hidden) return;
    unchanged = failures = 0;
    // 窗口重新可见时，首帧不与隐藏前的画面做时间平滑。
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
    useFallback();
    document.removeEventListener("visibilitychange", resume);
    window.removeEventListener("resize", moved);
  }

  return { moved, stop };
}
