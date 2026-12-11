import { useQuery } from "@tanstack/react-query";
import { getAppVersion } from "@/lib/constants";
import { queryClient } from "@/lib/query-client";
import { tauriCommands } from "@/lib/tauri";
import type { UpdateInfo } from "@/types/bilibili";

const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000; // 24 小时
const LAST_CHECK_KEY = "lastUpdateCheck";
const UPDATE_QUERY_KEY = ["app-update"] as const;

interface CachedUpdateCheck {
  checkedAt: number;
  info: UpdateInfo;
}

function readLastCheck(): CachedUpdateCheck | null {
  try {
    const cached = JSON.parse(localStorage.getItem(LAST_CHECK_KEY) ?? "null") as CachedUpdateCheck | null;
    if (typeof cached?.checkedAt === "number" && typeof cached.info?.currentVersion === "string"
        && typeof cached.info.hasUpdate === "boolean" && Array.isArray(cached.info.assets)) {
      return cached;
    }
  } catch {
    // 旧记录或 WebView 存储不可用时重新检查。
  }
  return null;
}

async function requestUpdateCheck(): Promise<UpdateInfo> {
  const info = await tauriCommands.update.check();
  try {
    localStorage.setItem(LAST_CHECK_KEY, JSON.stringify({ checkedAt: Date.now(), info }));
  } catch {
    // 存储失败时，本次检查结果仍可在当前窗口使用。
  }
  return info;
}

async function loadUpdateCheck(): Promise<UpdateInfo> {
  const cached = readLastCheck();
  const currentVersion = cached && await getAppVersion().catch(() => null);
  if (!cached || cached.info.currentVersion !== currentVersion) {
    return requestUpdateCheck();
  }

  const age = Date.now() - cached.checkedAt;
  if (age >= 0 && age < CHECK_INTERVAL_MS) return cached.info;
  return requestUpdateCheck().catch(() => cached.info);
}

export function checkForAppUpdate(): Promise<UpdateInfo> {
  return queryClient.fetchQuery({
    queryKey: UPDATE_QUERY_KEY,
    queryFn: requestUpdateCheck,
    staleTime: 0,
    retry: false,
  });
}

export function useUpdateCheck(enabled: boolean): UpdateInfo | null {
  const { data } = useQuery({
    queryKey: UPDATE_QUERY_KEY,
    queryFn: loadUpdateCheck,
    enabled,
    staleTime: CHECK_INTERVAL_MS,
    refetchOnReconnect: false,
    retry: false,
  });
  return enabled && data?.hasUpdate ? data : null;
}
