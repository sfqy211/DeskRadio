const PURPLE_WING =
  "M 31 43.7 L 29 42 L 26.8 40 L 24.6 38 L 23 35.7 L 21 33.2 L 19.1 31.4 L 18.7 28 L 19 25 L 21 26.4 L 22.5 26 L 20.6 24 L 18.5 22 L 16.5 20 L 14.8 18 L 14.7 14 L 15 10.7 L 17 12.4 L 19 14.3 L 21 16 L 23.2 18 L 25.6 20 L 27.5 22 L 26.5 25 L 27 28.6 L 28.9 31 L 29.5 34 L 30.2 37 L 30.9 41 Z";

const PURPLE_STAR =
  "M 32.5 5 Q 33.7 9.2 36.2 10.4 Q 39.4 12.2 41 13 Q 37 15.4 34.2 18.2 Q 33 19.7 32.5 21 Q 31.5 19.5 29 16.5 Q 26.2 14.4 24 13 Q 27.3 11.3 29.6 9.6 Q 31.6 8.5 32.5 5 Z";

const GOLD_WING =
  "M 30 42.2 L 28 40 L 25.5 38 L 23.5 36 L 21.4 34 L 19.3 32 L 18.5 29 L 21 29.8 L 20 27.6 L 18 26 L 15.5 24 L 16 20.5 L 18 22.2 L 17.5 20 L 15.5 18 L 13.5 16 L 11.5 14 L 11.6 10 L 12 8 L 14.5 10 L 16.5 12 L 19 14 L 21 16 L 23 17.8 L 25 19.6 L 26 22 L 25.7 25 L 24 28 L 26 30.8 L 28.6 32 L 29.7 35 L 30.3 38 Z";

const GOLD_STAR =
  "M 32.5 5 Q 33.8 9.1 36.2 10.4 Q 39.5 12.1 41 13 Q 37.2 15.6 34.8 17.8 Q 33.2 19.6 32.5 21.3 Q 31.8 19.6 30 17 Q 26.8 14.6 24 13 Q 27.2 11.3 29.5 9.7 Q 31.6 8.5 32.5 5 Z";

const NOVA_WING =
  "M 29.5 41.5 L 27 39.8 L 25 37.8 L 23 35.8 L 20.8 34 L 19 31.8 L 18.2 30 L 20 28.4 L 18 26.6 L 15.9 25 L 14.5 22 L 16.2 20 L 14 18.3 L 12 16.7 L 11 13 L 11 10.3 L 11.8 9.8 L 13 10.7 L 15 12.6 L 17 14.3 L 19 16.1 L 21 18.1 L 23.3 20 L 25 22 L 25 25.5 L 23.5 28 L 25 30.5 L 27.8 32 L 28.6 35 L 29.3 38 Z";

const NOVA_STAR =
  "M 31.5 5.6 Q 32.7 9.7 34.5 10.8 Q 37.2 12.2 39.3 13.5 Q 35.8 15.7 33.2 18.1 Q 32 19.6 31.5 21.7 Q 30.8 19.8 28.4 17.3 Q 25.8 15.2 23.5 13.5 Q 26.6 11.8 28.4 10.3 Q 30.7 8.7 31.5 5.6 Z";

const NOVA_GEM =
  "M 31 22.4 L 33.7 26 L 35.2 27 L 33 28.5 L 31 30.5 L 29.9 28.6 L 27.5 27 L 29.4 25 Z";

export function GloryLightLevelSvg({
  level,
  height,
}: {
  level: number;
  height: number;
}) {
  const lv = Math.min(80, Math.max(61, Math.round(level)));
  const width = (height * 108) / 48;

  const isPurple = lv <= 69;
  const isNova = lv >= 80;
  const isGold = !isPurple && !isNova;

  const textX = isNova ? 73 : lv === 61 || lv === 71 ? 75.5 : 75;
  const fontSize = isNova ? 34 : 33;
  const textY = isNova ? 36.7 : 36;

  return (
    <svg
      viewBox="0 0 108 48"
      width={width}
      height={height}
      style={{ display: "block", flex: "none", overflow: "visible" }}
    >
      <rect
        className="glory-light-pill"
        x="1"
        y="1"
        width="106"
        height="46"
        rx="23"
      />

      {isPurple && (
        <g className="glory-light-emblem">
          <path className="glory-light-emblem" d={PURPLE_WING} />
          <path
            className="glory-light-emblem"
            d={PURPLE_WING}
            transform="translate(65 0) scale(-1 1)"
          />
          <path className="glory-light-emblem" d={PURPLE_STAR} />
        </g>
      )}

      {isGold && (
        <g className="glory-light-emblem">
          <path className="glory-light-emblem" d={GOLD_WING} />
          <path
            className="glory-light-emblem"
            d={GOLD_WING}
            transform="translate(65 0) scale(-1 1)"
          />
          <path className="glory-light-emblem" d={GOLD_STAR} />
        </g>
      )}

      {isNova && (
        <g className="glory-light-emblem">
          <path className="glory-light-emblem" d={NOVA_WING} />
          <path
            className="glory-light-emblem"
            d={NOVA_WING}
            transform="translate(62.5 0) scale(-1 1)"
          />
          <path className="glory-light-emblem" d={NOVA_STAR} />
          <path
            className="glory-light-emblem"
            d={NOVA_GEM}
            opacity={0.72}
          />
        </g>
      )}

      <text
        className="glory-light-text"
        x={textX}
        y={textY}
        textAnchor="middle"
        fontFamily="Arial, Helvetica, sans-serif"
        fontWeight={700}
        fontSize={fontSize}
      >
        {lv}
      </text>
    </svg>
  );
}
