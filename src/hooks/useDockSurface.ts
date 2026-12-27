import { useLayoutEffect, useRef } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { startBackgroundRuntime } from "@/lib/adaptive/runtime";
import { tauriCommands } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settings-store";
import type { DockPhase, DockSide } from "./useWindowDock";

const appWindow = getCurrentWindow();

/** 玻璃在 WebView 下方，必须直接裁剪原生窗。普通主题仍使用 CSS 位移。 */
export function useDockSurface(visible: boolean, compact: boolean, phase: DockPhase, side: DockSide, duration: number) {
  const enabled = useSettingsStore(s => s.settings.appearance.autoThemeFromBackground);
  const setOverride = useSettingsStore(s => s.setBackgroundThemeOverride);
  const root = useRef<HTMLElement>(null);
  const progress = useRef(1);
  const ready = useRef<Promise<boolean> | null>(null);
  const active = enabled && visible && !compact && phase !== "collapsed";

  useLayoutEffect(() => {
    if (phase === "collapsed") progress.current = 0;
    else if (phase === "normal" || compact) progress.current = 1;
  }, [phase, compact]);

  useLayoutEffect(() => {
    const element = root.current;
    if (!active || !element?.isConnected) return;
    let disposed = false;
    let cleanup: (() => void) | undefined;
    const glass = tauriCommands.room.setDanmakuGlass;
    // 先裁剪再启用材质，不能让扩窗的第一帧露出完整背景。
    ready.current = (async () => {
      const clipped = await clip(element, progress.current);
      if (disposed) return false;
      if (!clipped) {
        setOverride(null);
        return false;
      }
      const applied = await glass(true);
      if (disposed) return false;
      if (!applied) {
        setOverride(null);
        return false;
      }
      element.setAttribute("data-glass", "");
      // 跨屏时 CSS 宽高可能完全不变，只有原生窗口的物理尺寸发生变化。
      // 缩放通知可能早于系统调整窗口大小，合并同帧通知后按最新位置和动画进度裁剪。
      let frame = 0;
      const syncClip = () => {
        if (disposed || frame) return;
        frame = requestAnimationFrame(() => {
          frame = 0;
          if (!disposed && element.isConnected) void clip(element, progress.current);
        });
      };
      const resized = appWindow.onResized(syncClip).catch(() => undefined);
      const scaled = appWindow.onScaleChanged(syncClip).catch(() => undefined);
      const resize = new ResizeObserver(syncClip);
      resize.observe(element);
      cleanup = () => {
        resize.disconnect();
        cancelAnimationFrame(frame);
        void resized.then(off => off?.());
        void scaled.then(off => off?.());
        element.removeAttribute("data-glass");
      };
      return true;
    })().catch(() => {
      if (!disposed) {
        setOverride(null);
        void glass(false).catch(() => {});
      }
      return false;
    });
    return () => {
      disposed = true;
      cleanup?.();
      ready.current = null;
      void glass(false).catch(() => {});
    };
  }, [active, setOverride]);

  const runtime = useRef<ReturnType<typeof startBackgroundRuntime> | null>(null);
  function startSampling() {
    if (runtime.current) return;
    runtime.current = startBackgroundRuntime({
      sample: tauriCommands.room.sampleBackgroundGrid,
      onTheme: setOverride,
      onSceneChange: () => {
        if (progress.current === 1) void tauriCommands.room.setDanmakuGlass(true, true).catch(() => {});
      },
    });
  }

  useLayoutEffect(() => {
    if (!active || !ready.current) return;
    let disposed = false;
    const unlisten = appWindow.onMoved(() => runtime.current?.moved()).catch(() => undefined);
    void ready.current.then(applied => {
      if (applied && !disposed && progress.current > 0) startSampling();
    });
    return () => {
      disposed = true;
      runtime.current?.stop();
      runtime.current = null;
      void unlisten.then(off => off?.());
    };
  }, [active]);

  useLayoutEffect(() => {
    if (enabled) return () => setOverride(null);
  }, [enabled, setOverride]);

  useLayoutEffect(() => {
    const element = root.current;
    if (!element?.isConnected || compact || phase === "collapsed") return;
    if (phase === "normal") {
      element.style.removeProperty("transform");
      element.style.removeProperty("visibility");
      if (element.hasAttribute("data-glass")) void clip(element, 1);
      return;
    }

    let cancelled = false;
    let raf = 0;
    const opening = phase === "expanded";
    const from = progress.current;
    const to = opening ? 1 : 0;
    const ms = duration * Math.abs(to - from);
    const firstOpen = opening && from === 0;
    if (firstOpen) element.style.visibility = "hidden";

    const animate = (native: boolean) => {
      if (cancelled) return;
      if (native) element.style.removeProperty("transform");
      const start = performance.now();
      const step = (now: number) => {
        const t = ms ? Math.min(1, Math.max(0, (now - start) / ms)) : 1;
        const eased = opening ? 1 - (1 - t) ** 2 : t ** 2;
        const value = from + (to - from) * eased;
        progress.current = value;
        if (native) {
          void clip(element, value);
        } else {
          const offset = (side === "right" ? 1 : -1) * (1 - value) * 100;
          element.style.transform = t === 1 && opening ? "" : `translate${side === "top" ? "Y" : "X"}(${offset}%)`;
        }
        if (t < 1) raf = requestAnimationFrame(step);
        else if (!opening) void tauriCommands.dock.collapse(appWindow.label).catch(() => {});
      };
      element.style.removeProperty("visibility");
      step(start);
    };

    if (firstOpen) {
      // 等收缩条卸载并绘制一帧，再扩窗。完整内容准备好后才开始揭开窗口。
      raf = requestAnimationFrame(() => {
        raf = requestAnimationFrame(async () => {
          const native = await ready.current ?? false;
          if (cancelled) return;
          await tauriCommands.dock.applyExpand(appWindow.label).catch(() => {});
          if (cancelled) return;
          // 只采样放大后的窗口，避免细条下方的颜色污染展开时的首帧。
          if (native) startSampling();
          raf = requestAnimationFrame(() => animate(native));
        });
      });
    } else {
      if (ready.current) void ready.current.then(animate);
      else animate(false);
    }
    return () => {
      cancelled = true;
      cancelAnimationFrame(raf);
    };
  }, [phase, side, compact, duration, active]);
  return root;
}

function clip(element: HTMLElement, progress: number) {
  const radius = parseFloat(getComputedStyle(element).borderTopLeftRadius);
  const zoom = Number(document.documentElement.style.zoom) || 1;
  return tauriCommands.room.setDanmakuGlassClip(progress, radius * zoom * window.devicePixelRatio).catch(() => false);
}
