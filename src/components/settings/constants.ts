import type { StatusBarMerged } from "@/types/bilibili";

/** 外观设置中 "隐藏xxx" 类型的 checkbox 配置 */
export const HIDE_APPEARANCE_KEYS = [
  "hideGloryLevel", "hideFanMedal", "hideAdminBadge",
  "hideUserIdColor", "hideUsername", "hideContributionRank",
] as const;

/** 活动栏（进场/点赞）显示模式选项 — 主页设置与弹幕窗外观面板共用 */
export const ACTIVITY_BAR_MODES = ["scroll", "latest", "hidden"] as const;

/** 活动栏内容过滤选项 — 主页设置与弹幕窗外观面板共用 */
export const ACTIVITY_FILTERS = ["all", "entry", "like"] as const;

/** 右上角信息栏可选项目（弹幕数、礼物营收已并入内容页签，不再占状态栏） */
export const STATUS_BAR_ITEMS = [
  "superChatCount", "guardCount",
  "liveDuration", "onlineCount", "watchedCount", "totalLikeCount",
] as const;
export type StatusBarItemKey = (typeof STATUS_BAR_ITEMS)[number];

/** 默认：直播时长与在线人数单独显示，其余全部合并进弹出面板 */
export const DEFAULT_STATUS_BAR_MERGED: StatusBarMerged = {
  danmakuCount: true,
  giftTotal: true,
  superChatCount: true,
  guardCount: true,
  liveDuration: false,
  onlineCount: false,
  watchedCount: true,
  totalLikeCount: true,
};

/** 信息项显示文案的 i18n key（desktop 命名空间） */
export const STATUS_BAR_LABEL_KEYS = {
  superChatCount: "liveWindow.statusSuperChatCount",
  guardCount: "liveWindow.statusGuardCount",
  liveDuration: "liveWindow.statusLiveDuration",
  onlineCount: "liveWindow.statusOnlineCount",
  watchedCount: "liveWindow.statusWatchedCount",
  totalLikeCount: "liveWindow.statusTotalLikeCount",
} as const satisfies Record<StatusBarItemKey, string>;
