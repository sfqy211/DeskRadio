/**
 * 轻量模式荣耀等级徽章（1-20 级）。
 *
 * 几何沿用原图 range-1-20.tsx 逐像素拟合的路径：
 * - 1-9：单 V 徽记
 * - 10-19：略扁 V 徽记 + 上方小菱形
 * - 20：同结构、整体放大
 * 视觉改为描边 + 淡底：胶囊、徽记、数字均不写死颜色，
 * 由集成侧 CSS 通过 .glory-light-pill / .glory-light-emblem / .glory-light-text 上色。
 */
const V_1_TO_9_PATH =
  "M19.73 11.12H20.77L32.85 25.59L44.93 11.12H45.97V23.07L32.85 38.22L19.73 23.07Z";

const V_10_TO_19_PATH =
  "M18.45 15.9H19.47L32.95 30.25L46.43 15.9H47.45V24.42L32.95 39.42L18.45 24.42Z";

const V_20_PATH =
  "M18.44 13.22H19.48L24.23 18.14V23.19L32.9 31.94L41.57 23.19V18.14L46.32 13.22H47.36V26L32.9 39.66L18.44 26Z";

const GEM_10_TO_19_PATH =
  "M32.96 8.96L38.04 14.96L32.96 20.97L27.89 14.96Z";

const GEM_20_PATH = "M32.9 10.97L38.11 16.84L32.9 22.7L27.69 16.84Z";

/**
 * 每个字符的 text-anchor="middle" 锚点（沿用原图逐字形拟合结果）。
 * 两位数字用 x="tensX onesX" 逐字定位，单字符则为单个 x。
 */
const TEXT_ANCHOR_X: Record<number, readonly number[]> = {
  1: [73.6],
  2: [74.6],
  3: [74.6],
  4: [74.6],
  5: [73.6],
  6: [74.6],
  7: [75.6],
  8: [74.6],
  9: [74.6],
  10: [64.6, 81.6],
  11: [66.6, 81.6],
  12: [64.6, 82.6],
  13: [64.6, 81.6],
  14: [64.6, 81.6],
  15: [64.6, 81.6],
  16: [64.6, 81.6],
  17: [65.6, 82.6],
  18: [64.6, 81.6],
  19: [64.6, 81.6],
  20: [65.6, 83.6],
};

export function GloryLightLevelSvg({ level, height }: { level: number; height: number }) {
  const lv = Number.isFinite(level) ? Math.min(20, Math.max(1, Math.round(level))) : 1;
  const isHighTier = lv >= 10;
  const isLevel20 = lv === 20;

  return (
    <svg
      viewBox="0 0 108 48"
      width={(height * 108) / 48}
      height={height}
      style={{ display: "block", flex: "none", overflow: "visible" }}
    >
      {/* 胶囊描边 + 淡底由集成 CSS 上色 */}
      <rect className="glory-light-pill" x="1" y="1" width="106" height="46" rx="23" />

      {isLevel20 ? (
        <>
          <path className="glory-light-emblem" d={GEM_20_PATH} opacity="0.85" />
          <path className="glory-light-emblem" d={V_20_PATH} />
        </>
      ) : isHighTier ? (
        <>
          <path className="glory-light-emblem" d={GEM_10_TO_19_PATH} opacity="0.85" />
          <path className="glory-light-emblem" d={V_10_TO_19_PATH} />
        </>
      ) : (
        <path className="glory-light-emblem" d={V_1_TO_9_PATH} />
      )}

      <text
        className="glory-light-text"
        x={TEXT_ANCHOR_X[lv].join(" ")}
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
