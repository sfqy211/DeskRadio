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

export function GloryLevelSvg({
  level,
  height,
}: {
  level: number;
  height: number;
}) {
  const width = (height * 108) / 48;
  const id = `glory-${level}`;

  const isPurple = level <= 69;
  const isNova = level >= 80;
  const isGold = !isPurple && !isNova;

  const textX = isNova ? 73 : level === 61 || level === 71 ? 75.5 : 75;
  const fontSize = isNova ? 34 : 32;
  const textY = isNova ? 36.7 : 36;

  return (
    <svg
      viewBox="0 0 108 48"
      width={width}
      height={height}
      style={{ display: "block", flex: "none", overflow: "visible" }}
    >
      <defs>
        {isPurple && (
          <>
            <linearGradient
              id={`${id}-wing`}
              gradientUnits="userSpaceOnUse"
              x1={0}
              y1={10}
              x2={0}
              y2={44}
            >
              <stop offset="0" stopColor="#C79EFF" />
              <stop offset="0.16" stopColor="#DDB8FF" />
              <stop offset="0.32" stopColor="#FFE5FF" />
              <stop offset="0.48" stopColor="#FFECFF" />
              <stop offset="0.66" stopColor="#F2D7FE" />
              <stop offset="0.84" stopColor="#E8C4FF" />
              <stop offset="1" stopColor="#DFB4FF" />
            </linearGradient>
            <linearGradient
              id={`${id}-star`}
              gradientUnits="userSpaceOnUse"
              x1={0}
              y1={5}
              x2={0}
              y2={21}
            >
              <stop offset="0" stopColor="#E2B8FF" />
              <stop offset="0.18" stopColor="#F7D5FF" />
              <stop offset="0.38" stopColor="#FCDDFF" />
              <stop offset="0.5" stopColor="#F9D8FF" />
              <stop offset="0.68" stopColor="#DDB5FF" />
              <stop offset="0.85" stopColor="#C79BFF" />
              <stop offset="1" stopColor="#C292FF" />
            </linearGradient>
          </>
        )}

        {isGold && (
          <>
            <linearGradient id={`${id}-bg`} x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stopColor="#8B3AA1" />
              <stop offset="0.5" stopColor="#8C308F" />
              <stop offset="1" stopColor="#8F287B" />
            </linearGradient>
            <linearGradient
              id={`${id}-edge`}
              gradientUnits="userSpaceOnUse"
              x1={24}
              y1={0}
              x2={84}
              y2={0}
            >
              <stop offset="0" stopColor="#D29C8B" stopOpacity="0" />
              <stop offset="0.14" stopColor="#D29C8B" stopOpacity="0.55" />
              <stop offset="0.34" stopColor="#D49D89" stopOpacity="0.9" />
              <stop offset="0.5" stopColor="#D49D87" stopOpacity="0.96" />
              <stop offset="0.66" stopColor="#D49D89" stopOpacity="0.9" />
              <stop offset="0.86" stopColor="#D29C8B" stopOpacity="0.55" />
              <stop offset="1" stopColor="#D29C8B" stopOpacity="0" />
            </linearGradient>
            <linearGradient
              id={`${id}-wing`}
              gradientUnits="userSpaceOnUse"
              x1={0}
              y1={8}
              x2={0}
              y2={42}
            >
              <stop offset="0" stopColor="#FFECF4" />
              <stop offset="0.18" stopColor="#FFF5F8" />
              <stop offset="0.34" stopColor="#FFFEFB" />
              <stop offset="0.48" stopColor="#FFF5E8" />
              <stop offset="0.6" stopColor="#FFE0B5" />
              <stop offset="0.75" stopColor="#FFD18F" />
              <stop offset="0.88" stopColor="#FBCB8A" />
              <stop offset="1" stopColor="#F6C98F" />
            </linearGradient>
            <radialGradient
              id={`${id}-star`}
              gradientUnits="userSpaceOnUse"
              cx={32.5}
              cy={13.8}
              r={9.5}
            >
              <stop offset="0" stopColor="#FFC75E" />
              <stop offset="0.3" stopColor="#FFD06B" />
              <stop offset="0.48" stopColor="#FFE49F" />
              <stop offset="0.65" stopColor="#FFF3D5" />
              <stop offset="0.82" stopColor="#FFF2F4" />
              <stop offset="1" stopColor="#FFE5FB" />
            </radialGradient>
          </>
        )}

        {isNova && (
          <>
            <linearGradient id={`${id}-bg`} x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stopColor="#8C228B" />
              <stop offset="0.25" stopColor="#982682" />
              <stop offset="0.5" stopColor="#AF2D6B" />
              <stop offset="0.65" stopColor="#BC3367" />
              <stop offset="0.8" stopColor="#D9656B" />
              <stop offset="1" stopColor="#F29969" />
            </linearGradient>
            <linearGradient id={`${id}-border`} x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stopColor="#FFC7BD" />
              <stop offset="0.25" stopColor="#FFD6B3" />
              <stop offset="0.5" stopColor="#FFDFB0" />
              <stop offset="0.75" stopColor="#FFE2A6" />
              <stop offset="1" stopColor="#FFD08A" />
            </linearGradient>
            <linearGradient
              id={`${id}-bottom-glow`}
              gradientUnits="userSpaceOnUse"
              x1={24}
              y1={0}
              x2={84}
              y2={0}
            >
              <stop offset="0" stopColor="#FFF0A6" stopOpacity="0" />
              <stop offset="0.2" stopColor="#FFF0A6" stopOpacity="0.55" />
              <stop offset="0.5" stopColor="#FFF0A6" stopOpacity="0.85" />
              <stop offset="0.8" stopColor="#FFF0A6" stopOpacity="0.55" />
              <stop offset="1" stopColor="#FFF0A6" stopOpacity="0" />
            </linearGradient>
            <linearGradient
              id={`${id}-wing`}
              gradientUnits="userSpaceOnUse"
              x1={0}
              y1={10}
              x2={0}
              y2={42}
            >
              <stop offset="0" stopColor="#FFC9FF" />
              <stop offset="0.12" stopColor="#FFD9FF" />
              <stop offset="0.26" stopColor="#FFF0FF" />
              <stop offset="0.38" stopColor="#FFFFFF" />
              <stop offset="0.5" stopColor="#FFF0EB" />
              <stop offset="0.62" stopColor="#FAD7C4" />
              <stop offset="0.75" stopColor="#F8D49C" />
              <stop offset="0.86" stopColor="#F6CF99" />
              <stop offset="0.94" stopColor="#F4C0A4" />
              <stop offset="1" stopColor="#EF93AE" />
            </linearGradient>
            <radialGradient
              id={`${id}-star`}
              gradientUnits="userSpaceOnUse"
              cx={31.5}
              cy={14.5}
              r={8.6}
            >
              <stop offset="0" stopColor="#FFEDC4" />
              <stop offset="0.22" stopColor="#FFC97F" />
              <stop offset="0.4" stopColor="#FFBB8A" />
              <stop offset="0.58" stopColor="#FFC9BC" />
              <stop offset="0.75" stopColor="#FFD6E4" />
              <stop offset="0.9" stopColor="#FFC2F2" />
              <stop offset="1" stopColor="#FFB4EE" />
            </radialGradient>
            <radialGradient
              id={`${id}-gem`}
              gradientUnits="userSpaceOnUse"
              cx={31.4}
              cy={26.4}
              r={4.5}
            >
              <stop offset="0" stopColor="#FFF0D5" />
              <stop offset="0.35" stopColor="#FFE2CD" />
              <stop offset="0.6" stopColor="#FFC7D6" />
              <stop offset="0.82" stopColor="#F8ACD5" />
              <stop offset="1" stopColor="#F292C2" />
            </radialGradient>
          </>
        )}
      </defs>

      <rect
        width={108}
        height={48}
        rx={24}
        fill={isPurple ? "#6C40C1" : `url(#${id}-bg)`}
        fillOpacity={isPurple ? 0.8 : 0.9}
      />

      {isPurple && (
        <>
          <g fill={`url(#${id}-wing)`}>
            <path d={PURPLE_WING} />
            <path d={PURPLE_WING} transform="translate(65 0) scale(-1 1)" />
          </g>
          <path d={PURPLE_STAR} fill={`url(#${id}-star)`} />
        </>
      )}

      {isGold && (
        <>
          <rect
            x={24}
            y={0}
            width={60}
            height={2}
            fill={`url(#${id}-edge)`}
          />
          <rect
            x={24}
            y={46}
            width={60}
            height={2}
            fill={`url(#${id}-edge)`}
          />
          <g fill={`url(#${id}-wing)`}>
            <path d={GOLD_WING} />
            <path d={GOLD_WING} transform="translate(65 0) scale(-1 1)" />
          </g>
          <path d={GOLD_STAR} fill={`url(#${id}-star)`} />
        </>
      )}

      {isNova && (
        <>
          <g fill={`url(#${id}-wing)`}>
            <path d={NOVA_WING} />
            <path d={NOVA_WING} transform="translate(62.5 0) scale(-1 1)" />
          </g>
          <path d={NOVA_STAR} fill={`url(#${id}-star)`} />
          <path d={NOVA_GEM} fill={`url(#${id}-gem)`} />
          <rect
            x={24}
            y={45.3}
            width={60}
            height={1.4}
            fill={`url(#${id}-bottom-glow)`}
          />
          <rect
            x={0.75}
            y={0.75}
            width={106.5}
            height={46.5}
            rx={23.25}
            fill="none"
            stroke={`url(#${id}-border)`}
            strokeWidth={1.5}
          />
        </>
      )}

      <text
        x={textX}
        y={textY}
        textAnchor="middle"
        fontFamily="Arial, Helvetica, sans-serif"
        fontWeight={700}
        fontSize={fontSize}
        fill={isNova ? "#FFEFF5" : isGold ? "#FFEEFE" : "#FDF4FF"}
        {...(isNova
          ? {
              stroke: "#FFE8F2",
              strokeWidth: 0.55,
              strokeOpacity: 0.8,
              paintOrder: "stroke",
            }
          : {})}
      >
        {level}
      </text>
    </svg>
  );
}
