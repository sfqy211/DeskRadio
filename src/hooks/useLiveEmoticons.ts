import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "@/i18n";
import { tauriCommands } from "@/lib/tauri";
import {
  applyEmoticonPackageOrder,
  clearEmoticonPackageOrder,
  isCustomPackageOrderActive,
  loadEmoticonPackageOrder,
  saveEmoticonPackageOrder,
  type EmoticonPackageOrder,
} from "@/lib/emoticon-order";
import { makePkgKey, type Emoticon, type EmoticonPackage } from "@/types/bilibili";

const EMPTY_PACKAGES: EmoticonPackage[] = [];
const EMPTY_FAVORITES: Emoticon[] = [];

/** 包权限取决于房间和账号，收藏只取决于账号。迟到的响应只能更新自己的缓存。 */
export function useLiveEmoticons(roomId: number | null, accountId: string | null, open: boolean) {
  const { t } = useTranslation("desktop");
  const client = useQueryClient();
  const enabled = open && !!roomId && !!accountId;
  const forceRef = useRef(false);
  const packages = useQuery({
    queryKey: ["live-emotes", roomId, accountId],
    queryFn: () => {
      const force = forceRef.current;
      forceRef.current = false;
      return tauriCommands.room.getEmoticons(roomId!, force, accountId ?? undefined);
    },
    enabled, staleTime: Infinity, retry: false,
  });
  const favorites = useQuery({
    queryKey: ["live-favorites", accountId],
    queryFn: () => tauriCommands.room.getFavoriteEmoticons(accountId ?? ""),
    enabled, staleTime: Infinity, retry: false,
  });
  const available = packages.data ?? EMPTY_PACKAGES;
  const saved = favorites.data ?? EMPTY_FAVORITES;
  const [selected, selectPackage] = useState<string | null>(null);
  const [packageOrder, setPackageOrder] = useState<EmoticonPackageOrder>(() =>
    loadEmoticonPackageOrder(roomId ?? 0, accountId),
  );

  useEffect(() => {
    setPackageOrder(loadEmoticonPackageOrder(roomId ?? 0, accountId));
  }, [roomId, accountId]);

  const { cachedEmotUrls, emoticonPackages, favoriteUniques, hasCustomOrder } = useMemo(() => {
    const urls = new Set<string>();
    // 收藏记录只决定顺序和成员，权限、解锁提示和发送参数一律取当前房间的表情。
    const byUnique = new Map<string, Emoticon>();
    for (const pkg of available) {
      for (const emote of pkg.emoticons) {
        if (emote.url) urls.add(emote.url);
        if (emote.emoticonUnique) byUnique.set(emote.emoticonUnique, emote);
      }
    }
    const filtered = saved.flatMap(item => {
      const current = item.emoticonUnique && byUnique.get(item.emoticonUnique);
      return current ? [current] : [];
    });
    const favoritePkg: EmoticonPackage = {
      pkgId: -1, pkgType: -1, pkgName: t("liveWindow.favorites"),
      currentCover: filtered[0]?.url, emoticons: filtered,
    };
    const rawPackages = [favoritePkg, ...available];
    const orderedPackages = applyEmoticonPackageOrder(rawPackages, packageOrder);
    return {
      cachedEmotUrls: urls,
      emoticonPackages: orderedPackages,
      favoriteUniques: new Set(saved.flatMap(e => e.emoticonUnique ? [e.emoticonUnique] : [])),
      hasCustomOrder: isCustomPackageOrderActive(rawPackages, orderedPackages),
    };
  }, [available, saved, t, packageOrder]);

  const reorderPackages = useCallback((nextOrdered: EmoticonPackage[]) => {
    setPackageOrder(saveEmoticonPackageOrder(nextOrdered, roomId ?? 0, accountId));
  }, [roomId, accountId]);

  const resetPackageOrder = useCallback(() => {
    setPackageOrder(clearEmoticonPackageOrder(roomId ?? 0, accountId));
  }, [roomId, accountId]);

  const toggleFavorite = useCallback(async (item: Emoticon) => {
    const key = item.emoticonUnique;
    if (!accountId || !key) return;
    const remove = favoriteUniques.has(key);
    try {
      if (remove) await tauriCommands.room.removeFavoriteEmoticon(accountId, key);
      else await tauriCommands.room.addFavoriteEmoticon(accountId, item);
      const queryKey = ["live-favorites", accountId];
      await client.cancelQueries({ queryKey });
      client.setQueryData<Emoticon[]>(queryKey, (old = []) => {
        const other = old.filter(e => e.emoticonUnique !== key);
        return remove ? other : [...other, item];
      });
    } catch (error) {
      console.error("收藏操作失败:", error);
    }
  }, [accountId, favoriteUniques, client]);

  const error = packages.error ?? favorites.error;
  return {
    cachedEmotUrls, emoticonPackages, favoriteUniques, hasCustomOrder,
    toggleFavorite, selectPackage, reorderPackages, resetPackageOrder,
    activePkgKey: selected && emoticonPackages.some(pkg => makePkgKey(pkg) === selected)
      ? selected : emoticonPackages[0] ? makePkgKey(emoticonPackages[0]) : null,
    loading: packages.isFetching || favorites.isFetching,
    error: error ? (error instanceof Error ? error.message : t("liveWindow.loadEmotesFailed")) : null,
    reload: () => {
      if (!enabled) return;
      forceRef.current = true;
      void packages.refetch();
      void favorites.refetch();
    },
  };
}
