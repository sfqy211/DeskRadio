import type { CSSProperties } from "react";
import type { Medal } from "@/types/danmaku";

export type BadgeStyle = "classic" | "light";

/** 与粉丝勋章共享的等级分档色。 */
const TIER_COLORS = [
  "#5963A5", // 1-10
  "#C474A4", // 11-20
  "#4AB3E7", // 21-30
  "#5781E4", // 31-40
  "#A779E6", // 41-50
  "#E05673", // 51-60
  "#F08632", // 61+
];
const UNLIGHTED_COLOR = "#919298";

function tierIndex(level: number): number {
  if (level <= 10) return 0;
  if (level <= 20) return 1;
  if (level <= 30) return 2;
  if (level <= 40) return 3;
  if (level <= 50) return 4;
  if (level <= 60) return 5;
  return 6;
}

function tierColor(level: number): string {
  return TIER_COLORS[tierIndex(level)];
}

// 统一徽记：上方菱形 + 下方翼形 V，呼应原版荣耀等级的轮廓
const GLORY_EMBLEM_PATHS = [
  "M7 0.8 9.1 2.7 7 4.6 4.9 2.7Z",
  "M.7 3.6 3.6 4.8 7 10.4 10.4 4.8l2.9-1.2-1.5 3.6L7 11.4 2.2 7.2Z",
];

/** 轻量风格荣耀等级：SVG 徽记 + 等级数字，样式与描边粉丝牌统一。 */
export function GloryLevelBadge({
  level,
  metaHeight,
  scale = 1,
  label,
}: {
  level: number;
  metaHeight: number;
  scale?: number;
  label: string;
}) {
  const tier = tierIndex(level);
  return (
    <span
      className="danmaku-glory-badge"
      role="img"
      aria-label={label}
      title={label}
      data-tier={tier + 1}
      style={{
        "--badge-color": tierColor(level),
        height: metaHeight,
        fontSize: Math.round(11 * scale),
      } as CSSProperties}
    >
      <svg
        className="danmaku-glory-emblem"
        viewBox="0 0 14 12"
        aria-hidden="true"
        focusable="false"
      >
        {GLORY_EMBLEM_PATHS.map((path) => (
          <path key={path} d={path} fill="currentColor" />
        ))}
      </svg>
      <span className="danmaku-glory-level">{level}</span>
    </span>
  );
}

/** 轻量风格粉丝牌：描边 + 淡底，未点亮时使用灰色。 */
export function LightMedalBadge({ medal, scale = 1 }: { medal: Medal; scale?: number }) {
  const color = medal.isLight ? tierColor(medal.level) : UNLIGHTED_COLOR;
  const label = `${medal.name} ${medal.level}`;
  return (
    <span
      className="danmaku-medal-badge danmaku-medal-light"
      title={label}
      aria-label={label}
      style={{
        "--badge-color": color,
        fontSize: Math.round(11 * scale),
      } as CSSProperties}
    >
      <span className="danmaku-medal-name">{medal.name}</span>
      <span className="danmaku-medal-level">{medal.level}</span>
    </span>
  );
}
