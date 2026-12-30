import type { CSSProperties } from "react";
import type { Medal } from "@/types/danmaku";
import { GloryLevelSvg as GloryLevelSvg1to20 } from "./glory/range-1-20";
import { GloryLevelSvg as GloryLevelSvg21to40 } from "./glory/range-21-40";
import { GloryLevelSvg as GloryLevelSvg41to60 } from "./glory/range-41-60";
import { GloryLevelSvg as GloryLevelSvg61to80 } from "./glory/range-61-80";
import { GloryLightLevelSvg as GloryLightLevelSvg1to20 } from "./glory/light-1-20";
import { GloryLightLevelSvg as GloryLightLevelSvg21to40 } from "./glory/light-21-40";
import { GloryLightLevelSvg as GloryLightLevelSvg41to60 } from "./glory/light-41-60";
import { GloryLightLevelSvg as GloryLightLevelSvg61to80 } from "./glory/light-61-80";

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

/** 荣耀等级轻量版沿用原图各等级段的胶囊色系，不用粉丝勋章分档色。 */
function gloryLevelColor(level: number): string {
  if (level <= 9) return "#5C7DBB";
  if (level <= 29) return "#547DCF";
  if (level <= 39) return "#4E76DC";
  if (level <= 49) return "#435ECE";
  if (level <= 59) return "#5845CB";
  if (level <= 69) return "#6C40C1";
  if (level <= 79) return "#8C3196";
  return "#D9656B";
}

/** 荣耀等级：按 variant 分发到精细复刻（经典）或轻量矢量（轻量）分段组件。 */
export function GloryLevelBadge({
  level,
  metaHeight,
  scale: _scale = 1,
  label,
  variant = "classic",
}: {
  level: number;
  metaHeight: number;
  scale?: number;
  label: string;
  variant?: "classic" | "light";
}) {
  const rangeIndex = level <= 20 ? 0 : level <= 40 ? 1 : level <= 60 ? 2 : 3;
  const ClassicSvg = [
    GloryLevelSvg1to20,
    GloryLevelSvg21to40,
    GloryLevelSvg41to60,
    GloryLevelSvg61to80,
  ][rangeIndex];
  const LightSvg = [
    GloryLightLevelSvg1to20,
    GloryLightLevelSvg21to40,
    GloryLightLevelSvg41to60,
    GloryLightLevelSvg61to80,
  ][rangeIndex];
  const Svg = variant === "light" ? LightSvg : ClassicSvg;
  return (
    <span
      className={`danmaku-glory-badge${variant === "light" ? " danmaku-glory-badge-light danmaku-glory-light-svg" : ""}`}
      role="img"
      aria-label={label}
      title={label}
      style={
        {
          height: metaHeight,
          "--badge-color": gloryLevelColor(level),
        } as CSSProperties
      }
    >
      <Svg level={level} height={metaHeight} />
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
