import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "@/i18n";
import type { Settings as SettingsType } from "@/types/bilibili";
import { useSettingsStore } from "@/stores/settings-store";
import { tauriCommands } from "@/lib/tauri";
import {
  HIDE_APPEARANCE_KEYS,
  ACTIVITY_BAR_MODES,
  ACTIVITY_FILTERS,
  STATUS_BAR_ITEMS,
  STATUS_BAR_LABEL_KEYS,
  DEFAULT_STATUS_BAR_MERGED,
} from "@/components/settings/constants";
import { OpacitySlider } from "@/components/settings/OpacitySlider";
import { FloatingPanel } from "@/components/danmaku/FloatingPanel";
import {
  PanelChip,
  PanelRow,
  PanelSection,
  PanelSegmented,
} from "@/components/ui/DanmakuPanel";
import { DanmakuWindowAppearanceSettings } from "@/components/danmaku/DanmakuWindowAppearanceSettings";

/** 仅在打开面板时订阅完整设置、检查本地字幕模型。 */
export function LiveAppearancePanel({ audioPlaying, onClose }: {
  audioPlaying: boolean;
  onClose: () => void;
}) {
  const { t: translate } = useTranslation("desktop");
  const sttAvailable = useSettingsStore((s) => s.sttAvailable);
  const patchSettings = useSettingsStore((s) => s.patchSettings);
  const settings = useSettingsStore((s) => s.settings);

  // 弹幕页设置变更：更新本地状态并持久化到磁盘
  const saveSettings = useSettingsStore((s) => s.saveSettings);
  const commitSettings = useCallback(
    (partial: Partial<SettingsType>) => {
      patchSettings(partial);
      void saveSettings();
    },
    [patchSettings, saveSettings]
  );
  const sttSettings = settings.stt;
  const opacity = settings.appearance.opacity;
  const [subtitleModelReady, setSubtitleModelReady] = useState<boolean | null>(null);
  useEffect(() => {
    if (!sttAvailable) {
      setSubtitleModelReady(null);
      return;
    }
    let cancelled = false;
    tauriCommands.stt
      .listModels()
      .then((models) => {
        if (!cancelled) setSubtitleModelReady(models.includes(sttSettings.modelId));
      })
      .catch(() => {
        if (!cancelled) setSubtitleModelReady(false);
      });
    return () => {
      cancelled = true;
    };
  }, [sttAvailable, sttSettings.modelId]);

  const subtitleHint = !sttAvailable
    ? translate("liveWindow.speechUnavailable")
    : subtitleModelReady === false
      ? translate("liveWindow.speechModelMissing")
      : sttSettings.enabled && !audioPlaying
        ? translate("liveWindow.speechStartAudio")
        : undefined;

  return (
    <FloatingPanel title={translate("liveWindow.appearance")} onClose={onClose}>
      <DanmakuWindowAppearanceSettings>
        <div className="space-y-1">
          <OpacitySlider
            value={opacity}
            onChange={(val) => commitSettings({ appearance: { opacity: val } } as Partial<SettingsType>)}
            className="min-h-[28px] py-0.5"
            labelClassName="panel-row-label"
            valueClassName="panel-field-value w-9 text-right"
          />

          {/* 实时字幕：与 设置 → 实时字幕 → 启用语音识别 是同一项，
              放在这里是为了看直播时不用为了关字幕跑回主窗口 */}
          <PanelRow label={translate("liveWindow.captions")} hint={subtitleHint}>
            <PanelSegmented
              ariaLabel={translate("liveWindow.captions")}
              items={[
                {
                  value: "on" as const,
                  label: translate("liveWindow.on"),
                  // 只在「打开」时要求可用，避免模型缺失时连关都关不掉
                  disabled: !sttAvailable || subtitleModelReady === false,
                  title: subtitleHint,
                },
                { value: "off" as const, label: translate("liveWindow.off") },
              ]}
              value={settings.stt.enabled ? "on" : "off"}
              onChange={(value) =>
                commitSettings({ stt: { ...settings.stt, enabled: value === "on" } })
              }
            />
          </PanelRow>

          <PanelRow label={translate("liveWindow.emoteStyle")}>
            <PanelSegmented
              ariaLabel={translate("liveWindow.emoteStyle")}
              items={[
                { value: "hidden" as const, label: translate("liveWindow.hidden") },
                { value: "text" as const, label: translate("liveWindow.text") },
                { value: "image" as const, label: translate("liveWindow.image") },
              ]}
              value={settings.appearance.emoticonStyle}
              onChange={(value) =>
                commitSettings({
                  appearance: { ...settings.appearance, emoticonStyle: value },
                })
              }
            />
          </PanelRow>

          <OpacitySlider
            value={settings.appearance.emoticonSize ?? 150}
            min={100}
            max={250}
            step={5}
            disabled={settings.appearance.emoticonStyle !== "image"}
            onChange={(emoticonSize) =>
              commitSettings({
                appearance: { ...settings.appearance, emoticonSize },
              })
            }
            label={translate("liveWindow.emoteSize")}
            className="min-h-[28px] py-0.5"
            labelClassName="panel-row-label"
            valueClassName="panel-field-value w-9 text-right"
          />

          <PanelRow label={translate("liveWindow.giftIcons")}>
            <PanelSegmented
              ariaLabel={translate("liveWindow.giftIcons")}
              items={[
                { value: "show" as const, label: translate("liveWindow.show") },
                { value: "hide" as const, label: translate("liveWindow.hidden") },
              ]}
              value={(settings.appearance.showGiftIcons ?? true) ? "show" : "hide"}
              onChange={(value) =>
                commitSettings({
                  appearance: { ...settings.appearance, showGiftIcons: value === "show" },
                })
              }
            />
          </PanelRow>

          <PanelRow label={translate("liveWindow.dockAnimation")}>
            <PanelSegmented
              ariaLabel={translate("liveWindow.dockSpeed")}
              items={[
                { value: "350" as const, label: translate("liveWindow.slow") },
                { value: "220" as const, label: translate("liveWindow.normal") },
                { value: "120" as const, label: translate("liveWindow.fast") },
                { value: "0" as const, label: translate("liveWindow.noAnimation") },
              ]}
              value={String(settings.appearance.dockAnimMs)}
              onChange={(value) =>
                commitSettings({ appearance: { dockAnimMs: Number(value) } } as Partial<SettingsType>)
              }
            />
          </PanelRow>

          <PanelSection title={translate("liveWindow.hideElements")}>
            <div className="flex flex-wrap gap-1.5">
              {HIDE_APPEARANCE_KEYS.map((key) => (
                <PanelChip
                  key={key}
                  selected={settings.appearance[key]}
                  onClick={() =>
                    commitSettings({
                      appearance: { ...settings.appearance, [key]: !settings.appearance[key] },
                    })
                  }
                >
                  {translate(`prefs.${key}`)}
                </PanelChip>
              ))}
              {/* 气泡背景默认显示，所以这里的按钮语义是「取消气泡背景」，
                  与上面那排「命中即隐藏」的字段反向 */}
              <PanelChip
                selected={settings.appearance.hideBubbleColor}
                onClick={() =>
                  commitSettings({
                    appearance: {
                      ...settings.appearance,
                      hideBubbleColor: !settings.appearance.hideBubbleColor,
                    },
                  })
                }
              >
                {translate("liveWindow.bubbleBackground")}
              </PanelChip>
            </div>
          </PanelSection>

          <PanelSection
            title={translate("liveWindow.statusBar")}
            description={translate("liveWindow.statusBarHint")}
          >
            <div className="flex flex-wrap gap-1.5">
              {STATUS_BAR_ITEMS.map((key) => {
                const merged = settings.appearance.statusBarMerged?.[key] ?? DEFAULT_STATUS_BAR_MERGED[key];
                return (
                  <PanelChip
                    key={key}
                    selected={!merged}
                    onClick={() =>
                      commitSettings({
                        appearance: {
                          ...settings.appearance,
                          statusBarMerged: {
                            ...(settings.appearance.statusBarMerged ?? DEFAULT_STATUS_BAR_MERGED),
                            [key]: !merged,
                          },
                        },
                      })
                    }
                  >
                    {translate(STATUS_BAR_LABEL_KEYS[key])}
                  </PanelChip>
                );
              })}
            </div>
          </PanelSection>

          <PanelRow label={translate("liveWindow.activity")}>
            <PanelSegmented
              ariaLabel={translate("liveWindow.activityMode")}
              items={ACTIVITY_BAR_MODES.map((value) => ({
                value,
                label: translate(`prefs.${value}`),
              }))}
              value={settings.appearance.activityBarMode}
              onChange={(value) =>
                commitSettings({
                  appearance: {
                    ...settings.appearance,
                    activityBarMode: value as typeof settings.appearance.activityBarMode,
                  },
                })
              }
            />
          </PanelRow>
          {settings.appearance.activityBarMode === "scroll" && (
            <PanelRow label={translate("liveWindow.activityFilter")}>
              <PanelSegmented
                ariaLabel={translate("liveWindow.activityFilter")}
                items={ACTIVITY_FILTERS.map((value) => ({
                  value,
                  label: translate(`prefs.${value}`),
                }))}
                value={settings.appearance.activityFilter}
                onChange={(value) =>
                  commitSettings({
                    appearance: {
                      ...settings.appearance,
                      activityFilter: value as typeof settings.appearance.activityFilter,
                    },
                  })
                }
              />
            </PanelRow>
          )}

          <PanelRow label={translate("liveWindow.compactSuperChatRow")}>
            <PanelSegmented
              ariaLabel={translate("liveWindow.compactSuperChat")}
              items={[
                { value: "hide" as const, label: translate("liveWindow.hidden") },
                { value: "show" as const, label: translate("liveWindow.show") },
              ]}
              value={settings.appearance.scInDanmaku ? "show" : "hide"}
              onChange={(value) =>
                commitSettings({
                  appearance: { ...settings.appearance, scInDanmaku: value === "show" },
                })
              }
            />
          </PanelRow>

          <PanelRow label={translate("liveWindow.priceColor")}>
            <PanelSegmented
              ariaLabel={translate("liveWindow.priceColor")}
              items={[
                { value: "color" as const, label: translate("liveWindow.colored") },
                { value: "plain" as const, label: translate("liveWindow.plain") },
              ]}
              value={(settings.appearance.plainPriceMessages ?? false) ? "plain" : "color"}
              onChange={(value) =>
                commitSettings({
                  appearance: {
                    ...settings.appearance,
                    plainPriceMessages: value === "plain",
                  },
                })
              }
            />
          </PanelRow>
        </div>
      </DanmakuWindowAppearanceSettings>
    </FloatingPanel>
  );
}
