import { useEffect, useState } from "react";
import { ArrowLeft } from "lucide-react";
import { useTranslation } from "@/i18n";
import { tauriCommands } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settings-store";
import { SettingsGroup, type SettingsPanelProps } from "./SettingsControls";

type HotwordInfo = Awaited<ReturnType<typeof tauriCommands.stt.getXAsrHotwordInfo>>;

export function XAsrHotwordsPage({ settings, patchSettings, onBack }: SettingsPanelProps & { onBack: () => void }) {
  const { t } = useTranslation("desktop");
  const [info, setInfo] = useState<HotwordInfo | null>(null);
  const [text, setText] = useState(() => settings.stt.xAsrHotwords.join("\n"));
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let cancelled = false;
    tauriCommands.stt.getXAsrHotwordInfo()
      .then((result) => { if (!cancelled) setInfo(result); })
      .catch((reason) => { if (!cancelled) setError(String(reason)); });
    return () => { cancelled = true; };
  }, []);

  const terms = [...new Set(text.split(/[\s,，、;；]+/).filter(Boolean))];
  const custom = terms.filter((word) => !info?.builtin.includes(word));
  const supported = new Set(info?.characters);
  const invalid = info ? custom.filter((word) =>
    word.length < 2 || word.length > 10 || [...word].some((char) => !supported.has(char))
  ) : [];

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      patchSettings({ stt: { ...settings.stt, xAsrHotwords: custom } });
      await useSettingsStore.getState().saveSettings();
      onBack();
    } catch (reason) {
      setError(String(reason));
      setSaving(false);
    }
  };

  return (
    <div className="space-y-5">
      <div className="flex items-center gap-2">
        <button type="button" className="settings-action" disabled={saving} onClick={onBack}>
          <ArrowLeft className="h-3.5 w-3.5" />{t("speechModels.back")}
        </button>
        <h3 className="text-[13px] font-semibold text-ink">{t("speechModels.hotwords")}</h3>
      </div>
      <SettingsGroup title={t("speechModels.customWords")} description={t("speechModels.customHint")}>
        <div className="settings-row-block">
          <textarea
            className="w-full resize-y select-text rounded-lg border border-[var(--border-subtle)] bg-transparent p-3 text-sm leading-relaxed text-ink outline-none focus:border-brand"
            aria-label={t("speechModels.customWords")}
            aria-invalid={invalid.length > 0}
            disabled={!info || saving}
            rows={6}
            spellCheck={false}
            placeholder={t("speechModels.placeholder")}
            value={text}
            onChange={(event) => setText(event.target.value)}
          />
          {invalid.length > 0 && (
            <p role="alert" className="mt-2 break-all text-xs text-rose-600 dark:text-rose-300">
              {t("speechModels.invalid", { words: invalid.join("、") })}
            </p>
          )}
          {error && <p role="alert" className="mt-2 break-all text-xs text-rose-600 dark:text-rose-300">{error}</p>}
          <div className="mt-3 flex items-center justify-between gap-3">
            <span className="text-xs text-ink-muted" role="status">
              {info && t("speechModels.wordCount", { total: custom.length - invalid.length })}
            </span>
            <button type="button" disabled={!info || saving || invalid.length > 0} onClick={() => void save()}
              className="rounded-lg bg-brand px-3 py-1.5 text-xs font-medium text-white hover:bg-brand/90 disabled:opacity-50">
              {t("speechModels.save")}
            </button>
          </div>
        </div>
      </SettingsGroup>
      {info && (
        <SettingsGroup title={t("speechModels.builtin")} description={t("speechModels.builtinHint")}>
          <div className="settings-row-block flex flex-wrap gap-2">
            {info.builtin.map((word) => (
              <span key={word} className="rounded-md bg-black/5 px-2 py-1 text-xs text-ink dark:bg-white/10">{word}</span>
            ))}
          </div>
        </SettingsGroup>
      )}
    </div>
  );
}
