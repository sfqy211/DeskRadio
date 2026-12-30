/**
 * 荣耀等级 21-40 级轻量徽章（108x48 描边淡底风格）。
 *
 * 几何沿用原图 range-21-40.tsx 逐像素拟合的路径：
 * - 21-29：菱形 + V 字徽记
 * - 30-39：四芒星 + V 字徽记
 * - 40：双翼 + 四芒星
 * 视觉改为描边 + 淡底：胶囊、徽记、数字均不写死颜色，
 * 由集成侧 CSS 通过 .glory-light-pill / .glory-light-emblem / .glory-light-text 上色。
 */

const CHEVRON_V_PATH =
  "M 18.5 13.4 L 19.4 13.4 L 24.4 18.4 L 24.4 23.3 L 32.95 31.85 L 41.5 23.3 L 41.5 18.4 L 46.5 13.4 L 47.4 13.4 L 47.4 25.7 L 32.95 39.6 L 18.5 25.7 Z";

const CHEVRON_GEM_PATH =
  "M 32.95 10.9 L 37.75 16 Q 38.15 16.4 37.75 16.8 L 33.25 22.35 Q 32.95 22.7 32.65 22.35 L 28.15 16.8 Q 27.75 16.4 28.15 16 Z";

const STAR_V_PATH =
  "M 18.5 19 L 19.1 19 L 32.95 32.85 L 46.8 19 L 47.4 19 L 47.4 27.15 L 32.95 41.6 L 18.5 27.15 Z";

const STAR_PATH =
  "M 32.95 7.1 Q 35.55 13 41.4 15.7 Q 33.45 20.05 32.95 24.3 Q 32.45 20.05 24.5 15.7 Q 30.35 13 32.95 7.1 Z";

const WING_STAR_PATH =
  "M 32.95 5.8 Q 35.5 12.7 41.5 14.6 Q 35.5 18 32.95 23.6 Q 30.4 18 24.4 14.6 Q 30.4 12.7 32.95 5.8 Z";

const WING_LEFT_PATH =
  "M 15.7 15.85 L 18.1 17.5 L 26.2 22.5 L 32 33 L 32 41.4 C 27.8 36.6 25.4 31.5 24.1 28.6 L 19.9 28.6 C 17.3 27.7 15.6 26.5 15.2 24.6 L 15.2 16.6 Z";

const WING_RIGHT_PATH =
  "M 50.2 15.85 L 47.8 17.5 L 39.7 22.5 L 33.9 33 L 33.9 41.4 C 38.1 36.6 40.5 31.5 41.8 28.6 L 46 28.6 C 48.6 27.7 50.3 26.5 50.7 24.6 L 50.7 16.6 Z";

export function GloryLightLevelSvg({
  level,
  height,
}: {
  level: number;
  height: number;
}) {
  const lv = Number.isFinite(level)
    ? Math.min(40, Math.max(21, Math.round(level)))
    : 21;
  const isChevronTier = lv <= 29;
  const isStarTier = lv >= 30 && lv <= 39;
  const isWing = lv === 40;

  return (
    <svg
      viewBox="0 0 108 48"
      width={(height * 108) / 48}
      height={height}
      style={{ display: "block", flex: "none", overflow: "visible" }}
    >
      {/* 胶囊描边 + 淡底由集成 CSS 上色 */}
      <rect
        className="glory-light-pill"
        x="1"
        y="1"
        width="106"
        height="46"
        rx="23"
      />

      {isChevronTier && (
        <>
          <path
            className="glory-light-emblem"
            d={CHEVRON_GEM_PATH}
            opacity={0.85}
          />
          <path className="glory-light-emblem" d={CHEVRON_V_PATH} />
        </>
      )}

      {isStarTier && (
        <>
          <path
            className="glory-light-emblem"
            d={STAR_PATH}
            opacity={0.85}
          />
          <path className="glory-light-emblem" d={STAR_V_PATH} />
        </>
      )}

      {isWing && (
        <>
          <path
            className="glory-light-emblem"
            d={WING_LEFT_PATH}
            opacity={0.82}
          />
          <path
            className="glory-light-emblem"
            d={WING_RIGHT_PATH}
            opacity={0.82}
          />
          <path className="glory-light-emblem" d={WING_STAR_PATH} />
        </>
      )}

      <text
        className="glory-light-text"
        x="75"
        y="36"
        textAnchor="middle"
        fontFamily="Arial, Helvetica, sans-serif"
        fontWeight={700}
        fontSize={33}
      >
        {lv}
      </text>
    </svg>
  );
}
