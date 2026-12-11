import { useCallback, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ArrowUp, Maximize, Minus, X } from "lucide-react";
import { useTranslation } from "@/i18n";
import { CloseDialog } from "@/components/ui/CloseDialog";
import { UpdateDialog } from "@/components/ui/UpdateDialog";
import { BrandLogo } from "@/components/BrandLogo";
import { useUpdateCheck } from "@/hooks/useUpdateCheck";
import { APP_NAME } from "@/lib/constants";
import { tauriCommands } from "@/lib/tauri";
import { useSettingsStore } from "@/stores/settings-store";
import type { UpdateInfo } from "@/types/bilibili";
import "./TitleBar.css";

const appWindow = getCurrentWindow();

export function TitleBar() {
  const { t } = useTranslation();
  const { t: translateDesktop } = useTranslation("desktop");
  const appName = APP_NAME;
  const dblClickTimer = useRef(0);
  const [showCloseDialog, setShowCloseDialog] = useState(false);
  const [dialogUpdate, setDialogUpdate] = useState<UpdateInfo | null>(null);
  const updateInfo = useUpdateCheck(appWindow.label === "main");
  const closeBehavior = useSettingsStore((s) => s.settings.closeBehavior);
  const patchSettings = useSettingsStore((s) => s.patchSettings);
  const saveSettings = useSettingsStore((s) => s.saveSettings);

  const handleMouseDown = useCallback((e: React.MouseEvent) => {
    // 忽略按钮和通过 Portal 渲染的弹窗。
    if (!e.currentTarget.contains(e.target as Node) || (e.target as HTMLElement).closest("button")) return;

    // 双击切换最大化
    const now = Date.now();
    if (now - dblClickTimer.current < 300) {
      void appWindow.toggleMaximize();
      dblClickTimer.current = 0;
      return;
    }
    dblClickTimer.current = now;

    // 左键拖拽
    if (e.button === 0) {
      void appWindow.startDragging();
    }
  }, []);

  const handleClose = useCallback(() => {
    if (closeBehavior === "exit") {
      void tauriCommands.app.quit();
    } else if (closeBehavior === "hide") {
      void appWindow.hide();
    } else {
      setShowCloseDialog(true);
    }
  }, [closeBehavior]);

  const handleDialogHide = useCallback(() => {
    setShowCloseDialog(false);
    void appWindow.hide();
  }, []);

  const handleDialogExit = useCallback(() => {
    setShowCloseDialog(false);
    void tauriCommands.app.quit();
  }, []);

  const handleDialogCancel = useCallback(() => {
    setShowCloseDialog(false);
  }, []);

  const handleUpdateDismiss = useCallback(() => {
    setDialogUpdate(null);
  }, []);

  const handleRemember = useCallback((behavior: "hide" | "exit") => {
    patchSettings({ closeBehavior: behavior });
    void saveSettings();
  }, [patchSettings, saveSettings]);

  return (
    <div
      onMouseDown={handleMouseDown}
      className="workspace-titlebar relative z-20 flex h-10 shrink-0 select-none items-center"
    >
      <div className="flex flex-1 items-center gap-2 pl-3.5 pr-3">
        <div className="workspace-brand items-center" aria-label={appName}>
          <BrandLogo className="workspace-brand-logo text-brand" />
          <span className="workspace-brand-name flex items-center">{appName}</span>
        </div>
      </div>
      {updateInfo && (
        <button
          type="button"
          aria-haspopup="dialog"
          onClick={() => setDialogUpdate(updateInfo)}
          className="mr-2 inline-flex h-7 shrink-0 items-center gap-1.5 rounded-md px-2 text-xs font-medium text-ink-muted transition hover:bg-brand/10 hover:text-ink focus-visible:outline-2 focus-visible:outline-brand"
        >
          <ArrowUp className="h-3.5 w-3.5 text-brand" aria-hidden="true" />
          {translateDesktop("update.available")}
        </button>
      )}
      <div className="flex h-full">
        <button
          type="button"
          aria-label={t("window.minimize")}
          onClick={() => appWindow.minimize()}
          className="flex h-full w-11 items-center justify-center text-slate-400 transition hover:bg-black/[0.05] dark:text-slate-500 dark:hover:bg-white/[0.06]"
        >
          <Minus className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          aria-label={t("window.maximize")}
          onClick={() => appWindow.toggleMaximize()}
          className="flex h-full w-11 items-center justify-center text-slate-400 transition hover:bg-black/[0.05] dark:text-slate-500 dark:hover:bg-white/[0.06]"
        >
          <Maximize className="h-3 w-3" />
        </button>
        <button
          type="button"
          aria-label={t("window.close")}
          onClick={handleClose}
          className="flex h-full w-11 items-center justify-center text-slate-400 transition hover:bg-rose-500 hover:text-white dark:text-slate-500 dark:hover:bg-rose-500"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <CloseDialog
        open={showCloseDialog}
        onHide={handleDialogHide}
        onExit={handleDialogExit}
        onCancel={handleDialogCancel}
        onRemember={handleRemember}
      />
      {appWindow.label === "main" && createPortal(
        <UpdateDialog
          key={dialogUpdate?.latestVersion ?? updateInfo?.latestVersion}
          updateInfo={dialogUpdate}
          onDismiss={handleUpdateDismiss}
        />,
        document.body,
      )}
    </div>
  );
}
