import {
  LogIn,
  Share2,
  Sparkles,
  Star,
  ThumbsUp,
  UserCheck,
  UserPlus,
  type LucideIcon,
} from "lucide-react";
import type { DanmakuMessage } from "@/types/danmaku";

type ActivityAction = "entry" | "follow" | "share" | "specialFollow" | "mutualFollow" | "like" | "other";

const ACTIVITY_ACTION_META: Record<ActivityAction, { icon: LucideIcon; className: string; label: string }> = {
  entry: { icon: LogIn, className: "text-sky-500", label: "进入直播间" },
  follow: { icon: UserPlus, className: "text-brand", label: "关注了主播" },
  share: { icon: Share2, className: "text-violet-500", label: "分享了直播间" },
  specialFollow: { icon: Star, className: "text-amber-500", label: "特别关注了主播" },
  mutualFollow: { icon: UserCheck, className: "text-emerald-500", label: "和主播互相关注了" },
  like: { icon: ThumbsUp, className: "text-rose-500", label: "为主播点赞了" },
  other: { icon: Sparkles, className: "text-ink-muted", label: "活动动态" },
};

/** 按事件类型与动作归类：后端把交互行为（关注/分享/特别关注/互相关注）统一落在 entry 的 content 里。 */
function resolveActivityAction(item: DanmakuMessage): ActivityAction {
  if (item.type === "like") return "like";
  if (item.type !== "entry") return "other";
  switch (item.action) {
    case 1:
      return "entry";
    case 2:
      return "follow";
    case 3:
      return "share";
    case 4:
      return "specialFollow";
    case 5:
      return "mutualFollow";
    default:
      break;
  }
  const content = item.content ?? "";
  if (content.includes("特别关注")) return "specialFollow";
  if (content.includes("互相关注")) return "mutualFollow";
  if (content.includes("关注")) return "follow";
  if (content.includes("分享")) return "share";
  if (content.includes("进入")) return "entry";
  return "other";
}

/** 活动行完整文案：昵称 + 动作，用于整行悬浮提示。 */
export function describeActivity(item: DanmakuMessage): string {
  const action = resolveActivityAction(item);
  const { label } = ACTIVITY_ACTION_META[action];
  const actionText = action === "like" ? label : item.content || label;
  return `${item.username} ${actionText}`.trim();
}

/** 活动栏动作图标：不同动作（进场/关注/分享/点赞等）用不同图标和色相区分。 */
export function ActivityActionIcon({ item }: { item: DanmakuMessage }) {
  const action = resolveActivityAction(item);
  const { icon: Icon, className, label } = ACTIVITY_ACTION_META[action];
  const description = action === "like" ? label : item.content || label;
  return (
    <span
      role="img"
      aria-label={description}
      className={`danmaku-activity-icon pointer-events-auto inline-flex shrink-0 items-center ${className}`}
    >
      <Icon className="h-3.5 w-3.5" strokeWidth={2.25} aria-hidden="true" />
    </span>
  );
}
