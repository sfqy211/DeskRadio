import type { BackgroundTheme } from "@/lib/background-theme";
import { create } from "zustand";
import { emit } from "@tauri-apps/api/event";
import { tauriCommands } from "@/lib/tauri";
import type { Settings } from "@/types/bilibili";
import { DEFAULT_VISUAL, normalizeVisual } from "@/lib/visual-defaults";
import { DEFAULT_PRICE_COLORS } from "@/lib/price-chip";
import { DEFAULT_LOCALE, type Locale } from "@/i18n/languages";
import { DEFAULT_STATUS_BAR_MERGED } from "@/components/settings/constants";

/** 需要深合并的子对象键 */
const DEEP_KEYS = [
  "sendInterval", "rateLimit", "riskControl", "receive",
  "appearance", "notification", "cache", "audio", "listen", "stt", "filter", "shortcuts",
] as const;

/** 将部分设置与默认值深合并，确保所有子对象字段完整 */
function mergeSettings(base: Settings, incoming: Partial<Settings>): Settings {
  const merged = { ...base, ...incoming, locale: base.locale };
  for (const key of DEEP_KEYS) {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any -- 跨 key 联合类型无法静态推断
    (merged as any)[key] = { ...(base[key] as object), ...((incoming[key] ?? {}) as object) };
  }
  merged.visual = normalizeVisual(base.visual, incoming.visual);
  // appearance 下的嵌套对象需要再合并一层：旧持久化数据没有这些字段时，
  // 一级合并会用旧对象整体覆盖默认值，导致新增的嵌套配置为 undefined（曾致设置页崩溃）。
  const baseAppearance = base.appearance as Record<string, unknown>;
  const incomingAppearance = (incoming.appearance ?? {}) as Record<string, unknown>;
  const nestedAppearance: Record<string, unknown> = {};
  for (const [key, defaultValue] of Object.entries(baseAppearance)) {
    if (defaultValue && typeof defaultValue === "object" && !Array.isArray(defaultValue)) {
      const incomingValue = incomingAppearance[key];
      nestedAppearance[key] = {
        ...(defaultValue as object),
        ...((incomingValue && typeof incomingValue === "object" ? incomingValue : {}) as object),
      };
    }
  }
  (merged as unknown as Record<string, unknown>).appearance = {
    ...baseAppearance,
    ...incomingAppearance,
    ...nestedAppearance,
  };
  return merged;
}

export const defaultSettings: Settings = {
  locale: DEFAULT_LOCALE,
  visual: DEFAULT_VISUAL,
  sendInterval: { min: 1.5, max: 3 },
  rateLimit: { maxPerWindow: 20, windowSec: 30 },
  riskControl: {
    randomInterval: true,
    jitter: true,
    autoPauseOnMute: true,
    appendRandomSuffix: false
  },
  receive: {
    autoConnect: true,
    autoReconnect: true,
    reconnectInterval: 5,
    maxReconnectInterval: 60,
    entryAction: false
  },
  appearance: {
    theme: "system",
    motion: "system",
    autoThemeFromBackground: false,
    fontSize: 14,
    showMedal: true,
    showLevel: true,
    hideGloryLevel: false,
    hideFanMedal: false,
    hideAdminBadge: false,
    hideUserIdColor: false,
    hideUsername: false,
    hideContributionRank: false,
    hideBubbleColor: false,
    opacity: 90,
    emoticonStyle: "image",
    emoticonSize: 150,
    activityBarMode: "latest",
    activityFilter: "all",
    statusBarMerged: { ...DEFAULT_STATUS_BAR_MERGED },
    scInDanmaku: true,
    plainPriceMessages: false,
    showGiftIcons: true,
    priceColors: { ...DEFAULT_PRICE_COLORS },
    dockAnimMs: 220,
    themeAccentLight: "#E11D48",
    themeAccentDark: "#FB7185",
    titleBarButtons: {
      pin: true,
      lock: true,
      inputOnly: true,
      passthrough: true,
      stealth: true,
      close: true,
      roomSwitcher: true,
    },
    danmakuWindow: {
      accentMode: "follow",
      accentColor: "#E11D48",
      functionBar: "pinned",
      dockEnabled: true,
      dockIndicator: true,
    }
  },
  notification: {
    muteAlert: true,
    cookieExpiry: true,
    sendSuccess: false,
    scAlert: false
  },
  cache: {
    messageLimit: 200
  },
  audio: {
    defaultVolume: 80,
    muted: false,
    autoPlay: false,
    outputDeviceId: "",
    outputDeviceLostAction: "continue"
  },
  listen: {
    autoNext: true,
    subtitleFontSize: 16,
    subtitleAutoFollow: true,
    subtitleShowTime: false
  },
  stt: {
    enabled: false,
    modelId: "sherpa-onnx-sense-voice-funasr-nano-int8-2025-12-17",
    xAsrHotwords: [],
    syncDelayMs: 0,
    customModelDir: null
  },
  filter: {
    blockedUsers: [],
    blockedKeywords: []
  },
  closeBehavior: "ask",
  silentStart: false,
  startupView: "danmaku",
  showAvatars: true,
  shortcuts: {
    toggleWindow: "Ctrl+Alt+D",
    toggleInputOnly: "Ctrl+Alt+B",
    toggleAudio: null,
    toggleMute: null,
    uiZoomIn: "Ctrl+=",
    uiZoomOut: "Ctrl+-",
    uiZoomReset: "Ctrl+0",
  }
};

interface SettingsState {
  settings: Settings;
  sttAvailable: boolean;
  setSettings: (settings: Settings) => void;
  setLocale: (locale: Locale) => void;
  setSttAvailable: (available: boolean) => void;
  patchSettings: (partial: Partial<Settings>) => void;
  saveSettings: () => Promise<void>;
  /**
   * 背景采样得出的主题覆盖（仅弹幕窗写入）。
   * null = 不覆盖，沿用设置里的 theme。主窗口永不设置它。
   */
  backgroundThemeOverride: BackgroundTheme | null;
  setBackgroundThemeOverride: (theme: BackgroundTheme | null) => void;
}

export const useSettingsStore = create<SettingsState>((set) => ({
  settings: defaultSettings,
  sttAvailable: true, // optimistic default; updated on app init
  setSettings: (settings) => set((state) => ({
    settings: mergeSettings({ ...defaultSettings, locale: state.settings.locale }, settings),
  })),
  setLocale: (locale) => set((state) => state.settings.locale === locale
    ? state
    : { settings: { ...state.settings, locale } }),
  setSttAvailable: (sttAvailable) => set({ sttAvailable }),
  patchSettings: (partial) => {
    set((state) => ({
      settings: mergeSettings(state.settings, partial),
    }));
    // 通知其他窗口设置已变更
    const { settings } = useSettingsStore.getState();
    emit("settings-changed", settings).catch(() => {});
  },
  saveSettings: async () => {
    const { settings } = useSettingsStore.getState();
    await tauriCommands.settings.update(settings);
  },
  backgroundThemeOverride: null,
  setBackgroundThemeOverride: (backgroundThemeOverride) => set({ backgroundThemeOverride }),
}));
