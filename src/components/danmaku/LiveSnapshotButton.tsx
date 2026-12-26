import { useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Camera, Check, Copy, ImageOff, Loader2, RefreshCw, X } from "lucide-react";
import { useTranslation } from "@/i18n";
import { formatDate } from "@/i18n/format";
import { tauriCommands } from "@/lib/tauri";
import type { LiveSnapshot } from "@/types/bilibili";
import { PanelButton, PanelIconButton } from "@/components/ui/DanmakuPanel";
import { DanmakuWindowButton } from "./DanmakuWindow";

export function LiveSnapshotButton({ roomId }: { roomId: number }) {
  const { t } = useTranslation("desktop");
  const [open, setOpen] = useState(false);
  const [frame, setFrame] = useState<LiveSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [failed, setFailed] = useState(false);
  const [copyState, setCopyState] = useState<"idle" | "pending" | "done" | "error">("idle");
  const request = useRef(0);

  const capture = async () => {
    const id = ++request.current;
    setLoading(true);
    setFailed(false);
    setCopyState("idle");
    try {
      const next = await tauriCommands.room.captureSnapshot(roomId);
      if (id !== request.current) return;
      if (next.roomId !== roomId || !next.imageBase64) throw new Error("Invalid snapshot");
      // 新帧可显示后再替换旧图，刷新失败仍可查看并复制原图。
      const image = new Image();
      image.src = `data:image/jpeg;base64,${next.imageBase64}`;
      await image.decode();
      if (id === request.current) setFrame(next);
    } catch {
      if (id === request.current) setFailed(true);
    } finally {
      if (id === request.current) setLoading(false);
    }
  };

  const changeOpen = (next: boolean) => {
    setOpen(next);
    if (next) {
      void capture();
    } else {
      request.current++;
      setFrame(null);
    }
  };

  const copy = async () => {
    if (!frame || loading || copyState === "pending") return;
    const id = request.current;
    setCopyState("pending");
    try {
      await tauriCommands.room.copySnapshot(frame.imageBase64);
      if (id === request.current) setCopyState("done");
    } catch {
      if (id === request.current) setCopyState("error");
    }
  };

  const capturedAt = frame?.capturedAt
    ? formatDate(new Date(frame.capturedAt * 1000), { hour: "2-digit", minute: "2-digit", second: "2-digit" })
    : "";
  const title = t("liveWindow.snapshot");
  const refresh = t("liveWindow.snapshotRefresh");
  const copyLabel = t(copyState === "done" ? "liveWindow.snapshotCopied" : "liveWindow.snapshotCopy");

  // 留在窗口的透明度、隐身和贴边动画容器内。
  return (
    <Dialog.Root open={open} onOpenChange={changeOpen}>
      <Dialog.Trigger asChild>
        <DanmakuWindowButton title={title} active={open}>
          <Camera />
        </DanmakuWindowButton>
      </Dialog.Trigger>
      <Dialog.Overlay data-interactive="" className="absolute inset-0 z-[60] bg-black/50" />
      <Dialog.Content
        aria-describedby={undefined}
        data-interactive=""
        className="panel-shell absolute inset-x-1.5 top-1/2 z-[61] max-h-[calc(100%-12px)] -translate-y-1/2 outline-none"
        onPointerDown={(event) => event.stopPropagation()}
      >
        <div className="panel-header">
          <Dialog.Title className="panel-title">{title}</Dialog.Title>
          <div className="panel-actions">
            {frame && (
              <PanelIconButton label={refresh} disabled={loading || copyState === "pending"} onClick={capture}>
                <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
              </PanelIconButton>
            )}
            <Dialog.Close asChild>
              <PanelIconButton label={t("panel.close")}><X className="h-3.5 w-3.5" /></PanelIconButton>
            </Dialog.Close>
          </div>
        </div>
        {frame ? (
          <>
            <img
              alt={title}
              src={`data:image/jpeg;base64,${frame.imageBase64}`}
              draggable={false}
              className="min-h-0 w-full bg-black object-contain"
            />
            <div className="panel-footer">
              <div className="mr-auto flex flex-wrap items-center gap-x-1.5 text-[11px] text-ink-muted" role="status">
                {frame.source === "keyframe" ? (
                  <span className="text-amber-700 dark:text-amber-300" title={t("liveWindow.snapshotCacheHint")}>
                    {t("liveWindow.snapshotCached")}
                  </span>
                ) : <span>{t("liveWindow.snapshotLive")}</span>}
                {capturedAt && <span className="tabular-nums">{capturedAt}</span>}
              </div>
              <PanelButton
                variant="primary"
                disabled={loading || copyState === "pending"}
                onClick={copy}
                aria-live="polite"
              >
                {copyState === "done" ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                {copyLabel}
              </PanelButton>
              {(failed || copyState === "error") && (
                <span role="alert" className="w-full text-[11px] text-rose-600 dark:text-rose-400">
                  {t(copyState === "error" ? "liveWindow.snapshotCopyFailed" : "liveWindow.snapshotRefreshFailed")}
                </span>
              )}
            </div>
          </>
        ) : (
          <div role="status" className="flex min-h-0 flex-col items-center gap-2 overflow-auto px-3 py-4 text-center text-ink-muted">
            {loading ? (
              <><Loader2 className="h-5 w-5 shrink-0 animate-spin" />{t("liveWindow.snapshotLoading")}</>
            ) : (
              <>
                <ImageOff className="h-5 w-5 shrink-0" />
                {t(roomId === 0 ? "liveWindow.snapshotUnavailable" : "liveWindow.snapshotFailed")}
                {roomId !== 0 && <PanelButton onClick={capture}>{t("liveWindow.snapshotRetry")}</PanelButton>}
              </>
            )}
          </div>
        )}
      </Dialog.Content>
    </Dialog.Root>
  );
}
