import type { EmoticonPackage } from "@/types/bilibili";
import { makePkgKey } from "@/types/bilibili";

const ORDER_ROOM_PREFIX = "emoticon_order_room_";
const ORDER_GLOBAL_KEY = "emoticon_order_global";

export interface EmoticonPackageOrder {
  room: string[] | null;
  global: string[] | null;
}

/** 房间专属/UP主大表情/充电表情（pkg_type 2/3/4）需要按房间存储 */
export function isRoomSpecificPackage(pkgType?: number): boolean {
  return pkgType === 2 || pkgType === 3 || pkgType === 4;
}

export function getDefaultPackageSortPriority(pkgType?: number): number {
  switch (pkgType) {
    case 0:
    case 1:
      return 0; // 系统表情、emoji
    case 2:
    case 3:
      return 1; // 房间专属、UP主大表情
    case 4:
      return 2; // 充电表情
    default:
      return 3; // 收藏、装扮表情/收藏集
  }
}

export function sortEmoticonPackagesDefault(packages: EmoticonPackage[]): EmoticonPackage[] {
  return [...packages].sort(
    (a, b) => getDefaultPackageSortPriority(a.pkgType) - getDefaultPackageSortPriority(b.pkgType),
  );
}

function orderStorageKey(roomId: number, accountId?: string | null): string {
  const suffix = accountId ? `_${accountId}` : "";
  return roomId ? `${ORDER_ROOM_PREFIX}${roomId}${suffix}` : `${ORDER_GLOBAL_KEY}${suffix}`;
}

function parseKeyArray(raw: string | null): string[] | null {
  if (!raw) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return null;
    const keys = parsed.filter((item): item is string => typeof item === "string" && item.length > 0);
    return keys.length > 0 ? keys : null;
  } catch {
    return null;
  }
}

export function loadEmoticonPackageOrder(
  roomId: number,
  accountId?: string | null,
): EmoticonPackageOrder {
  try {
    const room = roomId ? parseKeyArray(localStorage.getItem(orderStorageKey(roomId, accountId))) : null;
    const global = parseKeyArray(localStorage.getItem(orderStorageKey(0, accountId)));
    return { room, global };
  } catch {
    return { room: null, global: null };
  }
}

export function saveEmoticonPackageOrder(
  orderedPackages: EmoticonPackage[],
  roomId: number,
  accountId?: string | null,
): EmoticonPackageOrder {
  const roomKeys = orderedPackages.map(makePkgKey);
  const globalKeys = orderedPackages
    .filter((pkg) => !isRoomSpecificPackage(pkg.pkgType))
    .map(makePkgKey);

  try {
    if (roomId) {
      localStorage.setItem(orderStorageKey(roomId, accountId), JSON.stringify(roomKeys));
    }
    if (globalKeys.length > 0) {
      localStorage.setItem(orderStorageKey(0, accountId), JSON.stringify(globalKeys));
    }
  } catch {
    // 忽略存储空间受限等异常，保留内存态顺序
  }

  return {
    room: roomId ? roomKeys : null,
    global: globalKeys.length > 0 ? globalKeys : null,
  };
}

export function clearEmoticonPackageOrder(
  roomId: number,
  accountId?: string | null,
): EmoticonPackageOrder {
  try {
    if (roomId) {
      localStorage.removeItem(orderStorageKey(roomId, accountId));
    }
    localStorage.removeItem(orderStorageKey(0, accountId));
  } catch {
    // 忽略存储异常
  }
  return { room: null, global: null };
}

/**
 * 将已保存的排序应用到表情包列表：
 * - 若当前房间保存了完整顺序，按该顺序排列，新增包按默认优先级追加在末尾；
 * - 否则若存在全局顺序，保持房间专属包在默认槽位，将全局包按保存的相对顺序填入全局槽位；
 * - 否则回退到默认优先级排序。
 */
export function applyEmoticonPackageOrder(
  packages: EmoticonPackage[],
  order: EmoticonPackageOrder,
): EmoticonPackage[] {
  const defaultSorted = sortEmoticonPackagesDefault(packages);

  if (order.room && order.room.length > 0) {
    const rank = new Map<string, number>();
    order.room.forEach((key, index) => {
      if (!rank.has(key)) rank.set(key, index);
    });
    const saved: EmoticonPackage[] = [];
    const extras: EmoticonPackage[] = [];
    for (const pkg of defaultSorted) {
      if (rank.has(makePkgKey(pkg))) saved.push(pkg);
      else extras.push(pkg);
    }
    saved.sort((a, b) => (rank.get(makePkgKey(a)) ?? 0) - (rank.get(makePkgKey(b)) ?? 0));
    return [...saved, ...extras];
  }

  if (order.global && order.global.length > 0) {
    const rank = new Map<string, number>();
    order.global.forEach((key, index) => {
      if (!rank.has(key)) rank.set(key, index);
    });

    const globals = defaultSorted.filter((pkg) => !isRoomSpecificPackage(pkg.pkgType));
    const savedGlobals: EmoticonPackage[] = [];
    const extraGlobals: EmoticonPackage[] = [];
    for (const pkg of globals) {
      if (rank.has(makePkgKey(pkg))) savedGlobals.push(pkg);
      else extraGlobals.push(pkg);
    }
    savedGlobals.sort((a, b) => (rank.get(makePkgKey(a)) ?? 0) - (rank.get(makePkgKey(b)) ?? 0));
    const orderedGlobals = [...savedGlobals, ...extraGlobals];

    let globalCursor = 0;
    return defaultSorted.map((pkg) =>
      isRoomSpecificPackage(pkg.pkgType) ? pkg : orderedGlobals[globalCursor++] ?? pkg,
    );
  }

  return defaultSorted;
}

export function isCustomPackageOrderActive(
  rawPackages: EmoticonPackage[],
  orderedPackages: EmoticonPackage[],
): boolean {
  const defaultKeys = sortEmoticonPackagesDefault(rawPackages).map(makePkgKey);
  const currentKeys = orderedPackages.map(makePkgKey);
  if (defaultKeys.length !== currentKeys.length) return false;
  return defaultKeys.some((key, index) => key !== currentKeys[index]);
}
