type GradientStop = readonly [offset: string, color: string];

type LinearGradientSpec = {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  stops: readonly GradientStop[];
};

/**
 * 108x48 荣耀等级徽章，1-20 级。
 *
 * 矢量几何与配色依据 wealth-level/1.webp ... 20.webp 逐像素反推：
 * - 胶囊：实测为 108x48、rx=ry=24 的圆角矩形，alpha=153/255≈0.6，无描边。
 *   1-9 底色 #5c7dbb；10-20 底色 #547dcf。
 * - 1-9：单 V 徽记，质心约 x=32.85。
 * - 10-19：略扁的 V 徽记 + 上方异形菱形（约 10.1x12.0），质心 x≈32.95。
 * - 20：同结构但徽记整体放大（V 约 28.9x26.4，菱形约 10.4x11.7）。
 * 徽记内部为线性渐变（顶部近白、底部浅蓝紫），由内部像素采样拟合。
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

const V_1_TO_9_GRADIENT: LinearGradientSpec = {
  x1: 31.5,
  y1: 11.12,
  x2: 34.5,
  y2: 38.22,
  stops: [
    ["0%", "#f1fcff"],
    ["11%", "#ebf8ff"],
    ["33%", "#dff0ff"],
    ["51%", "#c9e4ff"],
    ["69%", "#b5d2fe"],
    ["88%", "#a1c4ff"],
    ["100%", "#93bbff"],
  ],
};

const V_10_TO_19_GRADIENT: LinearGradientSpec = {
  x1: 31.5,
  y1: 15.9,
  x2: 34.5,
  y2: 39.42,
  stops: [
    ["0%", "#e9f8ff"],
    ["18%", "#dfefff"],
    ["35%", "#d6e7ff"],
    ["51%", "#c1daff"],
    ["68%", "#b4cdff"],
    ["85%", "#afcaff"],
    ["100%", "#a6c5ff"],
  ],
};

const GEM_10_TO_19_GRADIENT: LinearGradientSpec = {
  x1: 33,
  y1: 8.96,
  x2: 33,
  y2: 20.97,
  stops: [
    ["0%", "#e0f4ff"],
    ["17%", "#d5e9ff"],
    ["34%", "#c9dfff"],
    ["51%", "#bfd8ff"],
    ["68%", "#aed0ff"],
    ["85%", "#a3c7ff"],
    ["100%", "#99c0ff"],
  ],
};

const V_20_GRADIENT: LinearGradientSpec = {
  x1: 33,
  y1: 13.22,
  x2: 33,
  y2: 39.66,
  stops: [
    ["0%", "#f6ffff"],
    ["10%", "#e5f5ff"],
    ["25%", "#e1eeff"],
    ["40%", "#d0e4ff"],
    ["55%", "#bcd7ff"],
    ["70%", "#aacbff"],
    ["85%", "#9fc5fc"],
    ["100%", "#91baff"],
  ],
};

const GEM_20_GRADIENT: LinearGradientSpec = {
  x1: 33,
  y1: 10.97,
  x2: 33,
  y2: 22.7,
  stops: [
    ["0%", "#e4f9ff"],
    ["17%", "#dcecff"],
    ["34%", "#d2deff"],
    ["51%", "#c5d7ff"],
    ["68%", "#b8cfff"],
    ["85%", "#a8c7ff"],
    ["100%", "#9ec0ff"],
  ],
};

/**
 * 每个字符的 text-anchor="middle" 锚点（按原图逐字形拟合）。
 * 原图数字随字宽略有微调，故 10-19 与 20 的两位数字不是简单等距居中；
 * 在 SVG 中用 x="tensX onesX" 逐字定位，字体与字号仍保持统一。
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

function renderStops(stops: readonly GradientStop[]) {
  return stops.map(([offset, color]) => (
    <stop key={offset} offset={offset} stopColor={color} />
  ));
}

export function GloryLevelSvg({ level, height }: { level: number; height: number }) {
  const lv = Number.isFinite(level) ? Math.min(20, Math.max(1, Math.round(level))) : 1;
  const isHighTier = lv >= 10;
  const isLevel20 = lv === 20;

  const vGradientId = `glory-lv${lv}-v-grad`;
  const gemGradientId = `glory-lv${lv}-gem-grad`;

  const vGradient = isLevel20
    ? V_20_GRADIENT
    : isHighTier
      ? V_10_TO_19_GRADIENT
      : V_1_TO_9_GRADIENT;

  return (
    <svg
      viewBox="0 0 108 48"
      width={(height * 108) / 48}
      height={height}
      style={{ display: "block", flex: "none", overflow: "visible" }}
    >
      <defs>
        <linearGradient
          id={vGradientId}
          gradientUnits="userSpaceOnUse"
          x1={vGradient.x1}
          y1={vGradient.y1}
          x2={vGradient.x2}
          y2={vGradient.y2}
        >
          {renderStops(vGradient.stops)}
        </linearGradient>
        {isHighTier ? (
          <linearGradient
            id={gemGradientId}
            gradientUnits="userSpaceOnUse"
            x1={(isLevel20 ? GEM_20_GRADIENT : GEM_10_TO_19_GRADIENT).x1}
            y1={(isLevel20 ? GEM_20_GRADIENT : GEM_10_TO_19_GRADIENT).y1}
            x2={(isLevel20 ? GEM_20_GRADIENT : GEM_10_TO_19_GRADIENT).x2}
            y2={(isLevel20 ? GEM_20_GRADIENT : GEM_10_TO_19_GRADIENT).y2}
          >
            {renderStops(
              (isLevel20 ? GEM_20_GRADIENT : GEM_10_TO_19_GRADIENT).stops,
            )}
          </linearGradient>
        ) : null}
      </defs>

      {/* 半透明胶囊底色：原图像素 alpha=153/255≈0.6，无边框 */}
      <rect
        x="0"
        y="0"
        width="108"
        height="48"
        rx="24"
        ry="24"
        fill={isHighTier ? "#547dcf" : "#5c7dbb"}
        fillOpacity="0.6"
      />

      {isLevel20 ? (
        <>
          <path d={GEM_20_PATH} fill={`url(#${gemGradientId})`} />
          <path d={V_20_PATH} fill={`url(#${vGradientId})`} />
        </>
      ) : isHighTier ? (
        <>
          <path d={GEM_10_TO_19_PATH} fill={`url(#${gemGradientId})`} />
          <path d={V_10_TO_19_PATH} fill={`url(#${vGradientId})`} />
        </>
      ) : (
        <path d={V_1_TO_9_PATH} fill={`url(#${vGradientId})`} />
      )}

      <text
        x={TEXT_ANCHOR_X[lv].join(" ")}
        y="35.8"
        textAnchor="middle"
        fill="#ffffff"
        fontFamily="Arial, Helvetica, sans-serif"
        fontWeight="700"
        fontSize="33"
      >
        {lv}
      </text>
    </svg>
  );
}
