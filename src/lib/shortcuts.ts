import type { ShortcutsSetting } from "@/types/bilibili";

export type ShortcutKey = keyof ShortcutsSetting;

export interface ShortcutActionDef {
  key: ShortcutKey;
  title: string;
  description?: string;
  /** 出厂默认绑定；null 表示默认不绑定 */
  default: string | null;
}

export const GLOBAL_SHORTCUT_ACTIONS = [
  { key: "toggleWindow", title: "shortcuts.toggle", description: "shortcuts.toggleHint", default: "Ctrl+Alt+D" },
  { key: "toggleInputOnly", title: "shortcuts.compact", description: "shortcuts.compactHint", default: "Ctrl+Alt+B" },
  { key: "toggleAudio", title: "shortcuts.audio", description: "shortcuts.audioHint", default: null },
  { key: "toggleMute", title: "shortcuts.mute", description: "shortcuts.muteHint", default: null },
] as const satisfies readonly ShortcutActionDef[];

export const ZOOM_SHORTCUT_ACTIONS = [
  { key: "uiZoomIn", title: "shortcuts.zoomIn", default: "Ctrl+=" },
  { key: "uiZoomOut", title: "shortcuts.zoomOut", default: "Ctrl+-" },
  { key: "uiZoomReset", title: "shortcuts.resetZoom", default: "Ctrl+0" },
] as const satisfies readonly ShortcutActionDef[];

/** 输入框惯例键（不可自定义），设置页与弹幕窗查看面板共用 */
export const COMPOSER_KEYS = "Enter / Esc / Alt+↑ / Alt+↓";
