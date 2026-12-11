import { i18n, useTranslation as useDesktopTranslation } from "@/i18n";
import { describeDesktopError } from "@/i18n/errors";
import { formatDate } from "@/i18n/format";
import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { ExternalLink, Download, Zap, Loader2 } from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { marked } from "marked";
import DOMPurify from "dompurify";
import { tauriCommands } from "@/lib/tauri";
import type { UpdateInfo } from "@/types/bilibili";

/** GitHub Release 下载加速代理（大陆可访问） */
const CDN_MIRROR_PREFIX = "https://ghfast.top/";

function cdnUrl(githubUrl: string): string {
  return CDN_MIRROR_PREFIX + githubUrl;
}

interface UpdateDialogProps {
  updateInfo: UpdateInfo | null;
  onDismiss: () => void;
}

export function UpdateDialog({ updateInfo, onDismiss }: UpdateDialogProps) {
  const { t: translate } = useDesktopTranslation("desktop");
  const titleId = useId();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const open = updateInfo !== null;
  const [downloading, setDownloading] = useState<string | null>(null);
  const [progress, setProgress] = useState({ downloaded: 0, total: 0 });
  const [downloadedFile, setDownloadedFile] = useState<{ path: string; name: string } | null>(null);

  const dismiss = useCallback(() => {
    dialogRef.current?.close();
    onDismiss();
  }, [onDismiss]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!open || !dialog) return;
    dialog.showModal();
    return () => dialog.close();
  }, [open]);

  // 监听下载进度
  useEffect(() => {
    if (!downloading) return;
    const unlisten = listen<{ downloaded: number; total: number }>(
      "download-progress",
      (event) => {
        setProgress(event.payload);
      }
    );
    return () => { void unlisten.then((fn) => fn()); };
  }, [downloading]);

  const changelogHtml = useMemo(
    () => (updateInfo?.changelog ? DOMPurify.sanitize(marked.parse(updateInfo.changelog, { async: false })) : ""),
    [updateInfo?.changelog]
  );

  const handleDownload = useCallback(async (url: string, filename: string) => {
    setDownloading(filename);
    setProgress({ downloaded: 0, total: 0 });
    setDownloadedFile(null);
    try {
      const filePath = await tauriCommands.update.download(url, filename);
      setDownloadedFile({ path: filePath, name: filename });
    } catch (e) {
      console.error("下载失败:", e);
      toast.error(describeDesktopError(e, i18n.t("desktop:update.downloadFailed")));
    } finally {
      setDownloading(null);
    }
  }, []);

  const handleOpenFile = useCallback(async () => {
    if (!downloadedFile) return;
    try {
      await tauriCommands.update.openFile(downloadedFile.path);
      dismiss();
    } catch (e) {
      console.error("打开文件失败:", e);
      toast.error(describeDesktopError(e, i18n.t("desktop:update.openFailed")));
    }
  }, [downloadedFile, dismiss]);

  if (!updateInfo) return null;

  const windowsAssets = updateInfo.assets.filter(
    (a) => a.name.endsWith(".exe") || a.name.endsWith(".msi") || a.name.endsWith(".zip")
  );

  const formatSize = (bytes: number) => {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  };

  const isDownloading = downloading !== null;
  const downloadPercent = progress.total > 0 ? Math.round((progress.downloaded / progress.total) * 100) : 0;

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        dismiss();
      }}
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) dismiss();
      }}
      className="workspace-dialog m-auto w-[calc(100%-2rem)] max-w-md rounded-lg bg-app-surface p-0 shadow-lg backdrop:bg-black/40 dark:bg-app-surface dark:ring-1 dark:ring-white/[0.06]"
    >
      <div className="flex flex-col p-6">
        <h3 id={titleId} className="text-lg font-semibold text-slate-900 dark:text-white">
          {translate("update.found")}{updateInfo.latestVersion}
        </h3>
        <p className="mt-1 text-xs text-slate-400 dark:text-slate-500">
          {translate("update.current")}{updateInfo.currentVersion}
          {updateInfo.publishedAt && (
            <> · {formatDate(new Date(updateInfo.publishedAt), { dateStyle: "medium" })}</>
          )}
        </p>

        <div
          className="update-changelog mt-4 max-h-48 overflow-y-auto rounded bg-app-surface p-3 text-sm text-slate-600 dark:bg-app-page dark:text-slate-300"
          dangerouslySetInnerHTML={{ __html: changelogHtml }}
        />

        {/* 下载进度 */}
        {isDownloading && (
          <div className="mt-3">
            <div className="mb-1 flex items-center justify-between text-xs text-slate-500 dark:text-slate-400">
              <span className="flex items-center gap-1">
                <Loader2 className="h-3 w-3 animate-spin" />
                {translate("update.downloading") + " "}{downloading}
              </span>
              <span>
                {formatSize(progress.downloaded)}
                {progress.total > 0 && ` / ${formatSize(progress.total)}`}
                {progress.total > 0 && ` (${downloadPercent}%)`}
              </span>
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10 dark:bg-white/[0.06]">
              <div
                className="h-full bg-brand transition-all"
                style={{ width: progress.total > 0 ? `${downloadPercent}%` : "100%" }}
              />
            </div>
          </div>
        )}

        <div className="mt-5 flex flex-wrap items-center gap-2">
          {/* 下载完成后显示打开按钮 */}
          {downloadedFile ? (
            <>
              <button
                onClick={() => void handleOpenFile()}
                className="inline-flex items-center gap-1.5 rounded bg-emerald-500 px-4 py-2 text-sm font-medium text-white transition hover:bg-emerald-400"
              >
                <Download className="h-4 w-4" />
                {translate("update.open") + " "}{downloadedFile.name}
              </button>
              <button
                onClick={() => setDownloadedFile(null)}
                className="rounded px-4 py-2 text-sm text-slate-500 transition hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-white/[0.04]"
              >
                {translate("update.retry")}
              </button>
            </>
          ) : !isDownloading && windowsAssets.length > 0 ? (
            windowsAssets.map((asset) => (
              <div key={asset.name} className="flex gap-1.5">
                <button
                  onClick={() => void handleDownload(cdnUrl(asset.downloadUrl), asset.name)}
                  disabled={isDownloading}
                  className="inline-flex items-center gap-1.5 rounded bg-brand px-4 py-2 text-sm font-medium text-white transition hover:bg-brand/90 disabled:cursor-not-allowed disabled:opacity-60"
                >
                  <Zap className="h-4 w-4" />
                  {asset.name.endsWith(".exe") ? translate("update.exe") : asset.name.endsWith(".msi") ? translate("update.msi") : translate("update.zip")}
                </button>
                <button
                  onClick={() => void handleDownload(asset.downloadUrl, asset.name)}
                  disabled={isDownloading}
                  className="inline-flex items-center gap-1.5 rounded border border-slate-200 px-3 py-2 text-sm text-slate-600 transition hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-60 dark:border-white/[0.06] dark:text-slate-300 dark:hover:bg-white/[0.04]"
                >
                  <Download className="h-4 w-4" />
                  GitHub
                </button>
              </div>
            ))
          ) : !isDownloading ? (
            <a
              href={updateInfo.releaseUrl}
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex items-center gap-1.5 rounded bg-brand px-4 py-2 text-sm font-medium text-white transition hover:bg-brand/90"
            >
              <ExternalLink className="h-4 w-4" />
              {translate("update.github")}
            </a>
          ) : null}
          <button
            onClick={dismiss}
            disabled={isDownloading}
            className="ml-auto rounded px-4 py-2 text-sm font-medium text-slate-600 transition hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-60 dark:text-slate-300 dark:hover:bg-white/[0.04]"
          >
            {translate("update.close")}
          </button>
        </div>
      </div>
    </dialog>
  );
}
