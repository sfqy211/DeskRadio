import { useLayoutEffect, useRef } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { startBackgroundRuntime } from "@/lib/adaptive/runtime";
import { attachSurface } from "@/lib/adaptive/surface";
import { tauriCommands } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settings-store";

/** 系统负责玻璃，采样只用于消息、控件和面板配色。 */
export function useBackgroundTheme(visible: boolean, compact: boolean, collapsed: boolean) {
  const enabled = useSettingsStore(s => s.settings.appearance.autoThemeFromBackground);
  const setOverride = useSettingsStore(s => s.setBackgroundThemeOverride);
  const root = useRef<HTMLElement>(null);
  const active = enabled && visible && !compact && !collapsed;

  useLayoutEffect(() => {
    const element = root.current;
    if (!active || !element) return;
    let disposed = false;
    let cleanup: (() => void) | undefined;
    const glass = tauriCommands.room.setDanmakuGlass;
    void glass(true).then(applied => {
      if (disposed) return;
      if (!applied) {
        setOverride(null);
        return;
      }
      const surface = attachSurface(element);
      const runtime = startBackgroundRuntime({
        sample: tauriCommands.room.sampleBackgroundGrid,
        onTheme: setOverride,
        onFrame: surface.draw,
        onMoving: surface.suspend,
        onSceneChange: () => { void glass(true, true).catch(() => {}); },
      });
      const unlisten = getCurrentWindow().onMoved(runtime.moved).catch(() => undefined);
      cleanup = () => {
        runtime.stop();
        surface.dispose();
        void unlisten.then(off => off?.());
      };
    }).catch(() => {
      // 原生效果不可用时保留用户的普通主题。
      if (!disposed) setOverride(null);
    });
    return () => {
      disposed = true;
      cleanup?.();
      // 透明 WebView 的 opacity 无法隐藏系统材质。
      void glass(false).catch(() => {});
    };
  }, [active, setOverride]);

  useLayoutEffect(() => {
    if (enabled) return () => setOverride(null);
  }, [enabled, setOverride]);
  return root;
}
