import { useEffect } from "react";
import { applyVisualTheme } from "@/lib/visual-theme";
import { useSettingsStore } from "@/stores/settings-store";

export function useTheme() {
  useEffect(() => {
    // 采样只更新 CSS 变量，不让每次颜色变化触发 App 和整个弹幕树重渲染。
    const apply = () => {
      const { settings, backgroundThemeOverride } = useSettingsStore.getState();
      applyVisualTheme(settings, backgroundThemeOverride);
    };
    apply();
    const unsubscribe = useSettingsStore.subscribe((state, previous) => {
      if (state.settings !== previous.settings || state.backgroundThemeOverride?.color !== previous.backgroundThemeOverride?.color) apply();
    });
    const queries = [window.matchMedia("(prefers-color-scheme: dark)"), window.matchMedia("(prefers-reduced-motion: reduce)")];
    queries.forEach(query => query.addEventListener("change", apply));
    return () => {
      unsubscribe();
      queries.forEach(query => query.removeEventListener("change", apply));
    };
  }, []);
}
