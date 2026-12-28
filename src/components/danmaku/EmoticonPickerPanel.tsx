import { useTranslation as useDesktopTranslation, i18n as desktopI18n } from "@/i18n";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronUp,
  Eye,
  EyeOff,
  GripVertical,
  RefreshCw,
  RotateCcw,
  Settings2,
  Star,
} from "lucide-react";
import {
  PanelButton,
  PanelEmpty,
  PanelIconButton,
  PanelNote,
} from "@/components/ui/DanmakuPanel";
import { FloatingPanel } from "@/components/danmaku/FloatingPanel";
import { ProxiedImage } from "@/components/ui/ProxiedImage";
import { isRoomSpecificPackage } from "@/lib/emoticon-order";
import type { Emoticon, EmoticonPackage } from "@/types/bilibili";
import { makePkgKey } from "@/types/bilibili";

function getPackageLabel(pkg: EmoticonPackage): string {
  return pkg.pkgName || desktopI18n.t("desktop:emotes.unnamedPack", { value: pkg.pkgId });
}

function cleanUpowerLabel(raw: string): string {
  const match = raw.trim().match(/^(?:upower_)?\[UPOWER_\d+_(.+)\]$/i);
  return match?.[1] ?? raw;
}

function getEmoticonLabel(emoticon: Emoticon): string {
  if (emoticon.descript) return cleanUpowerLabel(emoticon.descript);
  if (emoticon.emoji) return cleanUpowerLabel(emoticon.emoji);
  if (emoticon.emoticonUnique) {
    const cleaned = cleanUpowerLabel(emoticon.emoticonUnique);
    if (cleaned !== emoticon.emoticonUnique) return cleaned;
    const parts = emoticon.emoticonUnique.split("_");
    const last = parts[parts.length - 1];
    if (last && last.length > 1) return last;
  }
  return desktopI18n.t("desktop:emotes.title");
}

const HIDDEN_ROOM_PREFIX = "emoticon_hidden_room_";
const HIDDEN_GLOBAL_KEY = "emoticon_hidden_global";

function hiddenKey(roomId: number, accountId?: string | null): string {
  const suffix = accountId ? `_${accountId}` : "";
  return roomId ? `${HIDDEN_ROOM_PREFIX}${roomId}${suffix}` : `${HIDDEN_GLOBAL_KEY}${suffix}`;
}

function loadHiddenPkgIds(roomId: number, accountId?: string | null): { global: Set<number>; room: Set<number> } {
  try {
    const globalRaw = localStorage.getItem(hiddenKey(0, accountId));
    const global = new Set<number>(globalRaw ? (JSON.parse(globalRaw) as number[]) : []);

    const roomRaw = localStorage.getItem(hiddenKey(roomId, accountId));
    const room = new Set<number>(roomRaw ? (JSON.parse(roomRaw) as number[]) : []);

    return { global, room };
  } catch {
    return { global: new Set(), room: new Set() };
  }
}

function toggleHiddenPkg(
  pkgId: number,
  roomSpecific: boolean,
  roomId: number,
  accountId: string | undefined | null,
  hidden: { global: Set<number>; room: Set<number> },
): { global: Set<number>; room: Set<number> } {
  if (roomSpecific) {
    const key = hiddenKey(roomId, accountId);
    const next = new Set(hidden.room);
    if (next.has(pkgId)) next.delete(pkgId);
    else next.add(pkgId);
    localStorage.setItem(key, JSON.stringify([...next]));
    return { ...hidden, room: next };
  } else {
    const key = hiddenKey(0, accountId);
    const next = new Set(hidden.global);
    if (next.has(pkgId)) next.delete(pkgId);
    else next.add(pkgId);
    localStorage.setItem(key, JSON.stringify([...next]));
    return { ...hidden, global: next };
  }
}

function isPkgHidden(
  pkg: EmoticonPackage,
  hidden: { global: Set<number>; room: Set<number> },
): boolean {
  if (isRoomSpecificPackage(pkg.pkgType)) {
    return hidden.room.has(pkg.pkgId);
  }
  return hidden.global.has(pkg.pkgId);
}

export function EmoticonPickerPanel({
  roomId,
  accountId,
  loading,
  error,
  packages,
  activePkgKey,
  sending,
  favoriteUniques,
  hasCustomOrder = false,
  onClose,
  onReload,
  onSelectPackage,
  onSelectEmoticon,
  onToggleFavorite,
  onReorderPackages,
  onResetPackageOrder,
}: {
  roomId: number;
  accountId?: string | null;
  loading: boolean;
  error: string | null;
  packages: EmoticonPackage[];
  activePkgKey: string | null;
  sending: boolean;
  favoriteUniques?: Set<string>;
  hasCustomOrder?: boolean;
  onClose: () => void;
  onReload: () => void;
  onSelectPackage: (pkgKey: string) => void;
  onSelectEmoticon: (emoticon: Emoticon) => void;
  onToggleFavorite?: (emoticon: Emoticon) => void;
  onReorderPackages?: (ordered: EmoticonPackage[]) => void;
  onResetPackageOrder?: () => void;
}) {
  const { t: translate } = useDesktopTranslation("desktop");
  const [managing, setManaging] = useState(false);
  const [hidden, setHidden] = useState<{ global: Set<number>; room: Set<number> }>(
    () => loadHiddenPkgIds(roomId, accountId),
  );

  // WebView2 下 HTML5 DnD 会被原生文件拖放拦截，因此采用指针事件实现拖拽排序（同 RoomPage）
  const [draggingKey, setDraggingKey] = useState<string | null>(null);
  const [dragOrderKeys, setDragOrderKeys] = useState<string[] | null>(null);
  const dragOrderKeysRef = useRef<string[] | null>(null);
  const dragCleanupRef = useRef<(() => void) | null>(null);
  const dragStateRef = useRef<{
    pkgKey: string;
    startX: number;
    startY: number;
    active: boolean;
    baseKeys: string[];
  } | null>(null);

  useEffect(() => () => dragCleanupRef.current?.(), []);

  // 账号/房间变化时重新加载隐藏状态并清理拖拽态
  useEffect(() => {
    setHidden(loadHiddenPkgIds(roomId, accountId));
    dragCleanupRef.current?.();
    setDraggingKey(null);
    dragOrderKeysRef.current = null;
    setDragOrderKeys(null);
  }, [roomId, accountId]);

  const handleToggle = useCallback((pkg: EmoticonPackage) => {
    setHidden((prev) =>
      toggleHiddenPkg(pkg.pkgId, isRoomSpecificPackage(pkg.pkgType), roomId, accountId, prev),
    );
  }, [roomId, accountId]);

  const visiblePackages = useMemo(
    () => packages.filter((pkg) => !isPkgHidden(pkg, hidden)),
    [packages, hidden],
  );

  const managePackages = useMemo(() => {
    if (!dragOrderKeys) return packages;
    const byKey = new Map(packages.map((pkg) => [makePkgKey(pkg), pkg] as const));
    return dragOrderKeys
      .map((key) => byKey.get(key))
      .filter((pkg): pkg is EmoticonPackage => pkg != null);
  }, [dragOrderKeys, packages]);

  const activePackage =
    visiblePackages.find((pkg) => makePkgKey(pkg) === activePkgKey) ?? visiblePackages[0];
  const activeBtnRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!managing) {
      activeBtnRef.current?.scrollIntoView({ behavior: "smooth", block: "nearest", inline: "center" });
    }
  }, [activePkgKey, managing]);

  const movePackageBy = useCallback(
    (index: number, delta: -1 | 1) => {
      if (!onReorderPackages) return;
      const target = index + delta;
      if (target < 0 || target >= packages.length) return;
      const next = [...packages];
      const [moved] = next.splice(index, 1);
      next.splice(target, 0, moved);
      onReorderPackages(next);
    },
    [packages, onReorderPackages],
  );

  const handleRowMouseDown = useCallback(
    (pkg: EmoticonPackage, event: React.MouseEvent) => {
      if (!onReorderPackages || event.button !== 0) return;
      if ((event.target as HTMLElement).closest("button")) return;
      event.preventDefault();
      dragCleanupRef.current?.();

      const pkgKey = makePkgKey(pkg);
      const baseKeys = packages.map(makePkgKey);
      const setPreviewOrder = (keys: string[] | null) => {
        dragOrderKeysRef.current = keys;
        setDragOrderKeys(keys);
      };

      const applyPreview = (targetKey: string) => {
        const current = dragOrderKeysRef.current;
        if (!current) return;
        const from = current.indexOf(pkgKey);
        const to = current.indexOf(targetKey);
        if (from < 0 || to < 0 || from === to) return;
        const next = [...current];
        next.splice(from, 1);
        next.splice(to, 0, pkgKey);
        setPreviewOrder(next);
      };

      const cleanup = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp, true);
        window.removeEventListener("blur", onCancel);
        window.removeEventListener("contextmenu", onCancel, true);
        document.removeEventListener("visibilitychange", onVisibilityChange);
        dragCleanupRef.current = null;
        dragStateRef.current = null;
      };

      const resetDrag = () => {
        cleanup();
        setDraggingKey(null);
        setPreviewOrder(null);
      };

      const onMove = (move: MouseEvent) => {
        const state = dragStateRef.current;
        if (!state) return;
        if ((move.buttons & 1) === 0) {
          resetDrag();
          return;
        }
        if (!state.active) {
          if (Math.hypot(move.clientX - state.startX, move.clientY - state.startY) < 4) return;
          state.active = true;
          setDraggingKey(pkgKey);
          setPreviewOrder(state.baseKeys);
        }
        move.preventDefault();
        const hovered = document
          .elementFromPoint(move.clientX, move.clientY)
          ?.closest<HTMLElement>("[data-pkg-key]");
        if (hovered?.dataset.pkgKey) applyPreview(hovered.dataset.pkgKey);
      };

      const onUp = (upEvent: MouseEvent) => {
        if (upEvent.button !== 0) return;
        const state = dragStateRef.current;
        const finalKeys = state?.active ? dragOrderKeysRef.current : null;
        cleanup();
        if (finalKeys) {
          const byKey = new Map(packages.map((item) => [makePkgKey(item), item] as const));
          const ordered = finalKeys
            .map((key) => byKey.get(key))
            .filter((item): item is EmoticonPackage => item != null);
          if (ordered.length === packages.length) {
            onReorderPackages(ordered);
          }
        }
        setDraggingKey(null);
        setPreviewOrder(null);
      };

      const onCancel = () => resetDrag();
      const onVisibilityChange = () => {
        if (document.hidden) resetDrag();
      };

      dragStateRef.current = {
        pkgKey,
        startX: event.clientX,
        startY: event.clientY,
        active: false,
        baseKeys,
      };
      dragCleanupRef.current = cleanup;
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp, true);
      window.addEventListener("blur", onCancel);
      window.addEventListener("contextmenu", onCancel, true);
      document.addEventListener("visibilitychange", onVisibilityChange);
    },
    [packages, onReorderPackages],
  );

  return (
    <FloatingPanel
      title={translate("emotes.picker")}
      onClose={() => {
        dragCleanupRef.current?.();
        setManaging(false);
        onClose();
      }}
    >
      <div className="mb-3 flex items-center justify-between gap-3">
        <PanelNote>{managing ? translate("emotes.manageHint") : translate("emotes.sendHint")}</PanelNote>
        <div className="flex items-center gap-1">
          {managing && hasCustomOrder && onResetPackageOrder && (
            <PanelIconButton
              label={translate("emotes.resetOrder")}
              onClick={onResetPackageOrder}
            >
              <RotateCcw className="h-3.5 w-3.5" />
            </PanelIconButton>
          )}
          <PanelIconButton
            label={translate("emotes.refresh")}
            disabled={loading}
            onClick={onReload}
          >
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          </PanelIconButton>
          <PanelIconButton
            label={managing ? translate("emotes.finish") : translate("emotes.manage")}
            active={managing}
            onClick={() => {
              dragCleanupRef.current?.();
              setDraggingKey(null);
              dragOrderKeysRef.current = null;
              setDragOrderKeys(null);
              setManaging((v) => !v);
            }}
          >
            <Settings2 className="h-4 w-4" />
          </PanelIconButton>
        </div>
      </div>

      {loading ? (
        <PanelEmpty>{translate("emotes.loading")}</PanelEmpty>
      ) : error ? (
        <div className="space-y-2">
          <p className="panel-error">{error}</p>
          <PanelButton onClick={onReload}>{translate("emotes.retry")}</PanelButton>
        </div>
      ) : packages.length === 0 ? (
        <PanelEmpty>{translate("emotes.empty")}</PanelEmpty>
      ) : managing ? (
        <div className="space-y-1.5">
          {managePackages.map((pkg, index) => {
            const key = makePkgKey(pkg);
            const pkgHidden = isPkgHidden(pkg, hidden);
            const preview = pkg.emoticons[0];
            const isDragging = draggingKey === key;
            const isFavoritePkg = pkg.pkgId === -1;

            return (
              <div
                key={key}
                data-pkg-key={key}
                onMouseDown={(event) => handleRowMouseDown(pkg, event)}
                title={onReorderPackages ? translate("emotes.dragToReorder") : undefined}
                className={`flex items-center gap-2 rounded-md px-2 py-1.5 transition select-none ${
                  onReorderPackages ? (isDragging ? "cursor-grabbing" : "cursor-grab") : ""
                } ${
                  isDragging
                    ? "bg-brand/15 ring-1 ring-inset ring-brand/50"
                    : pkgHidden
                      ? "bg-[var(--panel-control-bg)] opacity-55"
                      : "bg-[var(--panel-control-bg)] hover:bg-[var(--panel-hover)]"
                }`}
              >
                {onReorderPackages && (
                  <GripVertical className="h-3.5 w-3.5 shrink-0 text-ink-muted/70" />
                )}
                <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded bg-[var(--panel-hover)]/60">
                  {isFavoritePkg ? (
                    <Star className="h-4 w-4 fill-amber-400 text-amber-400" />
                  ) : preview ? (
                    <ProxiedImage
                      src={preview.url}
                      alt={getPackageLabel(pkg)}
                      persistent
                      draggable={false}
                      className={`h-6 w-6 object-contain ${pkgHidden ? "grayscale" : ""}`}
                    />
                  ) : (
                    <span className="text-[10px] text-ink-muted">{translate("emotes.pack")}</span>
                  )}
                </div>
                <span className="min-w-0 flex-1 truncate text-xs text-ink">
                  {getPackageLabel(pkg)}
                </span>
                <span className="shrink-0 text-[10.5px] text-ink-muted tabular-nums">
                  {pkg.emoticons.length}
                </span>
                {onReorderPackages && (
                  <div className="flex shrink-0 items-center gap-0.5">
                    <button
                      type="button"
                      disabled={index === 0}
                      onClick={() => movePackageBy(index, -1)}
                      title={translate("emotes.moveUp")}
                      aria-label={translate("emotes.moveUp")}
                      className="flex h-6 w-6 items-center justify-center rounded text-ink-muted transition hover:bg-[var(--panel-hover)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-30"
                    >
                      <ChevronUp className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      disabled={index === managePackages.length - 1}
                      onClick={() => movePackageBy(index, 1)}
                      title={translate("emotes.moveDown")}
                      aria-label={translate("emotes.moveDown")}
                      className="flex h-6 w-6 items-center justify-center rounded text-ink-muted transition hover:bg-[var(--panel-hover)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-30"
                    >
                      <ChevronDown className="h-3.5 w-3.5" />
                    </button>
                  </div>
                )}
                {isFavoritePkg ? (
                  <span className="h-6 w-6 shrink-0" />
                ) : (
                  <button
                    type="button"
                    onClick={() => handleToggle(pkg)}
                    title={
                      pkgHidden
                        ? translate("emotes.show", { value: getPackageLabel(pkg) })
                        : translate("emotes.hide", { value: getPackageLabel(pkg) })
                    }
                    aria-label={
                      pkgHidden
                        ? translate("emotes.show", { value: getPackageLabel(pkg) })
                        : translate("emotes.hide", { value: getPackageLabel(pkg) })
                    }
                    className="flex h-6 w-6 shrink-0 items-center justify-center rounded transition hover:bg-[var(--panel-hover)]"
                  >
                    {pkgHidden ? (
                      <EyeOff className="h-3.5 w-3.5 text-ink-muted" />
                    ) : (
                      <Eye className="h-3.5 w-3.5 text-brand" />
                    )}
                  </button>
                )}
              </div>
            );
          })}
        </div>
      ) : (
        <>
          <div className="mb-3 overflow-x-auto pb-1">
            <div className="flex min-w-max gap-2">
              {visiblePackages.map((pkg, index) => {
                const active = pkg === activePackage;
                const preview = pkg.emoticons[0];
                return (
                  <button
                    key={`${pkg.pkgId}-${pkg.pkgType ?? 0}-${index}`}
                    ref={active ? activeBtnRef : undefined}
                    type="button"
                    onClick={() => onSelectPackage(makePkgKey(pkg))}
                    title={getPackageLabel(pkg)}
                    className={`relative flex h-10 w-10 shrink-0 items-center justify-center rounded-md transition ${
                      active
                        ? "bg-brand/10 text-brand ring-1 ring-inset ring-brand/30"
                        : "bg-[var(--panel-control-bg)] text-ink-muted hover:bg-[var(--panel-hover)]"
                    }`}
                  >
                    {pkg.pkgId === -1 ? (
                      <Star className={`h-5 w-5 ${active ? "fill-amber-400 text-amber-400" : "text-amber-400"}`} />
                    ) : preview ? (
                      <ProxiedImage
                        src={preview.url}
                        alt={getPackageLabel(pkg)}
                        persistent
                        className="h-7 w-7 object-contain"
                      />
                    ) : (
                      <span className="text-[10px]">{translate("emotes.pack")}</span>
                    )}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="grid grid-cols-5 gap-px">
            {activePackage?.pkgId === -1 && activePackage.emoticons.length === 0 ? (
              <div className="col-span-5 flex h-full items-center justify-center py-6 text-xs text-ink-muted">
                {translate("emotes.favoriteHint")}
              </div>
            ) : (
              activePackage?.emoticons.map((emoticon, index) => {
                const available = (emoticon.perm ?? 1) !== 0 && Boolean(emoticon.emoticonUnique);
                const isFav = favoriteUniques?.has(emoticon.emoticonUnique ?? "") ?? false;
                return (
                  <div
                    key={`${activePackage.pkgId}-${emoticon.emoticonUnique ?? emoticon.emoticonId ?? index}`}
                    className="relative"
                  >
                    <button
                      type="button"
                      disabled={!available || sending}
                      onClick={() => onSelectEmoticon(emoticon)}
                      title={
                        !available && emoticon.unlockShowText
                          ? `${getEmoticonLabel(emoticon)} (${emoticon.unlockShowText})`
                          : getEmoticonLabel(emoticon)
                      }
                      className={`flex h-full w-full flex-col items-center rounded-md p-1 text-center transition ${
                        available
                          ? "bg-[var(--panel-control-bg)] hover:bg-[var(--panel-hover)]"
                          : "cursor-not-allowed bg-[var(--panel-control-bg)] opacity-50"
                      }`}
                    >
                      <ProxiedImage
                        src={emoticon.url}
                        alt={getEmoticonLabel(emoticon)}
                        persistent
                        className="h-10 w-10 object-contain"
                      />
                      <span className="mt-1 line-clamp-2 text-[10.5px] text-ink-muted">
                        {getEmoticonLabel(emoticon)}
                      </span>
                    </button>
                    {onToggleFavorite && (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          onToggleFavorite(emoticon);
                        }}
                        className="absolute right-1 top-1 flex h-5 w-5 items-center justify-center rounded-full transition hover:bg-[var(--panel-hover)]"
                        title={isFav ? translate("emotes.unfavorite") : translate("emotes.favorite")}
                      >
                        <Star
                          className={`h-3 w-3 ${isFav ? "fill-amber-400 text-amber-400" : "text-ink-muted/60"}`}
                        />
                      </button>
                    )}
                  </div>
                );
              })
            )}
          </div>
        </>
      )}
    </FloatingPanel>
  );
}
