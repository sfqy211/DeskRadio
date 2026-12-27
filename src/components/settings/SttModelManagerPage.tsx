import { useTranslation as useDesktopTranslation } from "@/i18n";
import { useCallback, useEffect, useState } from "react";
import { ArrowLeft, CheckCircle2, Download, ExternalLink, FolderOpen, FolderPen, Loader2, RefreshCw, Undo2 } from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settings-store";
import type { SttCatalogEntry, SttModelDownloadEvent } from "@/types/bilibili";
import { XAsrHotwordsPage } from "./XAsrHotwordsPage";
import { SettingsGroup, type SettingsPanelProps } from "./SettingsControls";
import type { SttModelsState } from "./AudioSettings";

/** 官方模型发布页（asr-models release，含全部模型） */
const OFFICIAL_RELEASE_URL = "https://github.com/k2-fsa/sherpa-onnx/releases/tag/asr-models";

interface JobState {
  status: SttModelDownloadEvent["status"];
  downloaded: number;
  total: number;
  error: string | null;
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function SttModelManagerPage({ settings, patchSettings, sttModels, onBack }: SettingsPanelProps & {
  sttModels: SttModelsState;
  onBack: () => void;
}) {
  const { t: translate } = useDesktopTranslation("desktop");
  const available = useSettingsStore((state) => state.sttAvailable);
  const { catalog, models, loading, error, setError, refresh } = sttModels;
  const [jobs, setJobs] = useState<Record<string, JobState>>({});
  const [editingHotwords, setEditingHotwords] = useState(false);

  useEffect(() => {
    let cancelled = false;
    tauriCommands.stt
      .getDownloadStatus()
      .then((id) => {
        if (cancelled || !id) return;
        setJobs((prev) => ({
          ...prev,
          [id]: prev[id] ?? { status: "downloading", downloaded: 0, total: 0, error: null },
        }));
      })
      .catch(() => {});
    return () => { cancelled = true; };
  }, []);

  const handleDownloadEvent = useCallback(
    (event: SttModelDownloadEvent) => {
      setJobs((prev) => ({
        ...prev,
        [event.modelId]: {
          status: event.status,
          downloaded: event.downloaded,
          total: event.total,
          error: event.error,
        },
      }));
      if (event.status === "done") refresh();
    },
    [refresh]
  );

  useTauriEvent<SttModelDownloadEvent>("stt-model-download", handleDownloadEvent);

  const start = useCallback((modelId: string) => {
    tauriCommands.stt.startModelDownload(modelId).catch((reason) => {
      setJobs((prev) => ({
        ...prev,
        [modelId]: { status: "error", downloaded: 0, total: 0, error: String(reason) },
      }));
    });
  }, []);

  const cancel = useCallback((modelId: string) => {
    void tauriCommands.stt.cancelModelDownload(modelId);
  }, []);

  const openDirectory = async () => {
    try { await tauriCommands.stt.openModelDir(); }
    catch (reason) { setError(translate("speechModels.openFailed", { value: String(reason) })); }
  };

  /** 目录选择器：选定后落库并刷新模型列表（Rust 侧会停掉运行中的 STT 管线） */
  const changeDirectory = async () => {
    setError(null);
    try {
      const picked = await openDialog({ directory: true, multiple: false, title: translate("speechModels.chooseFolder") });
      if (typeof picked !== "string") return;
      await tauriCommands.stt.setModelDir(picked);
      // 同步本地 store：设置页下次自动保存带上的是新目录，避免旧值写回覆盖
      patchSettings({ stt: { ...settings.stt, customModelDir: picked } });
      refresh();
    } catch (reason) {
      setError(translate("speechModels.changeFailed", { value: String(reason) }));
    }
  };

  const resetDirectory = async () => {
    setError(null);
    try {
      await tauriCommands.stt.setModelDir(null);
      patchSettings({ stt: { ...settings.stt, customModelDir: null } });
      refresh();
    } catch (reason) {
      setError(translate("speechModels.resetFailed", { value: String(reason) }));
    }
  };

  const currentId = settings.stt.modelId;
  const selectModel = (modelId: string) => {
    patchSettings({ stt: { ...settings.stt, modelId } });
    void useSettingsStore.getState().saveSettings().catch((reason) => setError(String(reason)));
  };

  const busy = Object.values(jobs).some(
    (job) => job.status === "downloading" || job.status === "decompressing"
  );

  const current = catalog.find((entry) => entry.id === currentId);
  if (editingHotwords && current?.mode === "chinese" && models.includes(currentId)) {
    return <XAsrHotwordsPage settings={settings} patchSettings={patchSettings} onBack={() => setEditingHotwords(false)} />;
  }

  return (
    <div className="space-y-6">
      <div className="flex items-center gap-2">
        <button type="button" className="settings-action" onClick={onBack}>
          <ArrowLeft className="h-3.5 w-3.5" />{" " + translate("speechModels.back")}
        </button>
        <h3 className="text-[13px] font-semibold text-ink">{translate("speechModels.title")}</h3>
      </div>

      <SettingsGroup title={translate("speechModels.list")}>
        {loading ? (
          <p className="py-3 text-xs text-ink-muted" role="status">{translate("speechModels.loading")}</p>
        ) : (
          <div className="space-y-2 pt-3">
            {!current && currentId && catalog.length > 0 && (
              <p className="break-all text-xs leading-relaxed text-ink-muted" role="status">
                {translate(models.includes(currentId) ? "speechModels.legacy" : "audioSettings.missingModel", { model: currentId })}
              </p>
            )}
            {catalog.map((entry) => (
              <ManagerModelRow
                key={entry.id}
                entry={entry}
                installed={models.includes(entry.id)}
                isCurrent={entry.id === currentId}
                job={jobs[entry.id]}
                busy={busy}
                onSelect={selectModel}
                onStart={start}
                onCancel={cancel}
                onHotwords={() => setEditingHotwords(true)}
              />
            ))}
          </div>
        )}
        {error && <p className="pt-2 text-xs text-rose-600 dark:text-rose-300" role="alert">{error}</p>}
      </SettingsGroup>

      <SettingsGroup title={translate("speechModels.files")}>
        <div className="settings-row-block">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-[13px] text-ink">{translate("speechModels.folder")}</p>
            <div className="flex gap-2">
              <button type="button" className="settings-action" disabled={!available} onClick={() => void changeDirectory()}>
                <FolderPen className="h-3.5 w-3.5" />{" " + translate("speechModels.change")}
              </button>
              {settings.stt.customModelDir && (
                <button type="button" className="settings-action" disabled={!available} onClick={() => void resetDirectory()}>
                  <Undo2 className="h-3.5 w-3.5" />{" " + translate("speechModels.reset")}
                </button>
              )}
              <button type="button" className="settings-action" disabled={!available} onClick={refresh}>
                <RefreshCw className="h-3.5 w-3.5" />{" " + translate("speechModels.refresh")}
              </button>
              <button type="button" className="settings-action" disabled={!available} onClick={() => void openDirectory()}>
                <FolderOpen className="h-3.5 w-3.5" />{" " + translate("speechModels.open")}
              </button>
            </div>
          </div>
          {sttModels.modelDir && (
            <p className="mt-2 break-all select-text text-xs text-ink-muted">
              {sttModels.modelDir}
              {settings.stt.customModelDir && <span className="ml-2 text-ink-muted">{translate("speechModels.custom")}</span>}
            </p>
          )}
          <p className="mt-1 text-xs text-ink-muted">
            {translate("speechModels.folderHint")}
          </p>
          <details className="mt-2 text-xs leading-relaxed text-ink-muted">
            <summary className="cursor-pointer py-1">{translate("speechModels.manual")}</summary>
            <p className="mt-1">
              {translate("speechModels.manualHint")}
            </p>
          </details>
          <div className="mt-3 flex items-center justify-between">
            <button
              type="button"
              className="inline-flex items-center gap-1 text-xs text-ink-muted transition hover:text-brand"
              onClick={() => void openUrl(OFFICIAL_RELEASE_URL)}
            >
              <ExternalLink className="h-3 w-3" />{" " + translate("speechModels.official")}
            </button>
            <p className="text-xs text-ink-muted">{translate("speechModels.source")}</p>
          </div>
        </div>
      </SettingsGroup>
    </div>
  );
}

function ManagerModelRow({
  entry,
  installed,
  isCurrent,
  job,
  busy,
  onSelect,
  onStart,
  onCancel,
  onHotwords,
}: {
  entry: SttCatalogEntry;
  installed: boolean;
  isCurrent: boolean;
  job?: JobState;
  busy: boolean;
  onSelect: (id: string) => void;
  onStart: (id: string) => void;
  onCancel: (id: string) => void;
  onHotwords: () => void;
}) {
  const { id, mode, description, sizeBytes } = entry;
  const { t: translate } = useDesktopTranslation("desktop");
  const isJobBusy = job?.status === "downloading" || job?.status === "decompressing";
  const percent = job && job.total > 0 ? Math.round((job.downloaded / job.total) * 100) : 0;
  const selected = isCurrent && installed;
  const inner = (
    <>
      <div className="min-w-0 flex-1 basis-48">
        <p className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
          <span className={`text-sm font-medium ${selected ? "text-brand" : "text-ink"}`}>
            {translate(`speechModels.${mode}`)}
          </span>
          <span className="text-xs text-ink-muted">{description} · {formatSize(sizeBytes)}</span>
        </p>
        <span className="mt-1 block text-xs leading-relaxed text-ink-muted">
          {translate(`speechModels.${mode}Hint`)}
        </span>
      </div>
      {selected ? (
        <span className="inline-flex shrink-0 items-center gap-1 text-xs text-brand">
          <CheckCircle2 className="h-3.5 w-3.5" />
          {translate("speechModels.current")}
        </span>
      ) : installed ? (
        <span className="shrink-0 rounded px-2 py-1 text-xs text-ink-muted">{translate("speechModels.activate")}</span>
      ) : isJobBusy ? (
        <button
          type="button"
          className="shrink-0 rounded px-3 py-1.5 text-xs text-ink-muted transition hover:bg-black/5 dark:hover:bg-white/[0.06]"
          onClick={(e) => { e.stopPropagation(); onCancel(id); }}
        >
          {translate("speechModels.cancel")}
        </button>
      ) : (
        <button
          type="button"
          className="shrink-0 inline-flex items-center gap-1.5 rounded bg-brand px-3 py-1.5 text-xs font-medium text-white transition hover:bg-brand/90 disabled:cursor-not-allowed disabled:opacity-60"
          disabled={busy}
          onClick={(e) => { e.stopPropagation(); onStart(id); }}
        >
          <Download className="h-3.5 w-3.5" />{" " + translate("speechModels.download")}
        </button>
      )}
    </>
  );

  const cardClass =
    `flex w-full flex-wrap items-center justify-between gap-3 rounded-lg border p-3 text-left transition ${
      selected
        ? "border-brand/30 bg-brand/10"
        : "border-[var(--border-subtle)] hover:bg-black/5 dark:hover:bg-white/[0.04]"
    }`;

  return (
    <div>
      {installed && !selected ? (
        <button type="button" className={cardClass} onClick={() => onSelect(id)}>
          {inner}
        </button>
      ) : (
        <div className={cardClass} aria-current={selected || undefined}>
          {inner}
          {selected && mode === "chinese" && (
            <button type="button" className="settings-action" onClick={onHotwords}>
              {translate("speechModels.configure")}
            </button>
          )}
        </div>
      )}

      {job && job.status !== "done" && (
        <div className="mt-2 px-3">
          {job.status === "downloading" && (
            <>
              <div className="mb-1 flex items-center justify-between text-xs text-ink-muted">
                <span className="flex items-center gap-1">
                  <Loader2 className="h-3 w-3 animate-spin" />{" " + translate("speechModels.downloading")}
                </span>
                <span>
                  {formatSize(job.downloaded)}
                  {job.total > 0 && ` / ${formatSize(job.total)}（${percent}%）`}
                </span>
              </div>
              <div className="h-1.5 w-full overflow-hidden rounded-full bg-black/10 dark:bg-white/[0.06]">
                <div
                  className="h-full bg-brand transition-all"
                  style={{ width: job.total > 0 ? `${percent}%` : "100%" }}
                />
              </div>
            </>
          )}
          {job.status === "decompressing" && (
            <p className="flex items-center gap-1 text-xs text-ink-muted">
              <Loader2 className="h-3 w-3 animate-spin" />{" " + translate("speechModels.extracting")}
            </p>
          )}
          {job.status === "cancelled" && (
            <p className="text-xs text-ink-muted">{translate("speechModels.canceled")}</p>
          )}
          {job.status === "error" && (
            <p className="text-xs text-rose-600 dark:text-rose-300" role="alert">
              {job.error ?? translate("speechModels.failed")}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
