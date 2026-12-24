import { useLayoutEffect, useRef } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { startBackgroundRuntime } from "@/lib/adaptive/runtime";
import { attachSurface } from "@/lib/adaptive/surface";
import { tauriCommands } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settings-store";

/** 窗口只负责生命周期。采样和逐帧数据不经过 React 或全局设置。 */
export function useBackgroundTheme(visible: boolean, compact: boolean, collapsed: boolean) {
  const enabled = useSettingsStore(s => s.settings.appearance.autoThemeFromBackground);
  const setOverride = useSettingsStore(s => s.setBackgroundThemeOverride);
  const canvas = useRef<HTMLCanvasElement>(null);

  const surface = useRef<ReturnType<typeof attachSurface> | null>(null);

  // 隐身淡出时保留底图，仅停止采样；重新出现时无需切回固定颜色。
  useLayoutEffect(() => {
    if (!enabled || compact || collapsed || !canvas.current) return;
    surface.current = attachSurface(canvas.current);
    return () => {
      surface.current?.dispose();
      surface.current = null;
    };
  }, [enabled, compact, collapsed]);

  useLayoutEffect(() => {
    if (!enabled || !visible || collapsed) return;
    const runtime = startBackgroundRuntime({
      sample: tauriCommands.room.sampleBackgroundGrid,
      onTheme: setOverride,
      onFrame: frame => surface.current?.draw(frame),
    });
    const unlisten = getCurrentWindow().onMoved(runtime.wake).catch(() => undefined);
    return () => {
      runtime.stop();
      void unlisten.then(off => off?.());
    };
  }, [enabled, visible, compact, collapsed, setOverride]);

  // 隐身或吸附收起时保留上次配色，退出或关闭跟随时才还原。
  useLayoutEffect(() => {
    if (enabled) return () => setOverride(null);
  }, [enabled, setOverride]);
  return enabled && !collapsed && !compact ? canvas : null;
}
