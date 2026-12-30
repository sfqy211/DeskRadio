type GloryTier = "chevron" | "star" | "wing";

function getGloryTier(level: number): GloryTier {
  if (level >= 40) return "wing";
  if (level >= 30) return "star";
  return "chevron";
}

function clampGloryLevel(level: number): number {
  if (!Number.isFinite(level)) return 21;
  return Math.min(40, Math.max(21, Math.round(level)));
}

export function GloryLevelSvg({ level, height }: { level: number; height: number }) {
  const lv = clampGloryLevel(level);
  const tier = getGloryTier(lv);
  const id = `glory-${lv}`;
  const width = (height * 108) / 48;

  const bgColor = tier === "wing" ? "#435ECE" : tier === "star" ? "#4E76DC" : "#547DCF";
  const bgOpacity = tier === "wing" ? 0.698 : 0.6;

  return (
    <svg
      viewBox="0 0 108 48"
      width={width}
      height={height}
      style={{ display: "block", flex: "none", overflow: "visible" }}
    >
      <defs>
        <linearGradient
          id={`${id}-bg`}
          gradientUnits="userSpaceOnUse"
          x1="0"
          y1="0"
          x2="0"
          y2="48"
        >
          <stop offset="0" stopColor={bgColor} />
          <stop offset="1" stopColor={bgColor} />
        </linearGradient>

        {tier === "chevron" && (
          <>
            <linearGradient
              id={`${id}-v`}
              gradientUnits="userSpaceOnUse"
              x1="0"
              y1="13"
              x2="0"
              y2="39"
            >
              <stop offset="0" stopColor="#DFF0FF" />
              <stop offset="0.15" stopColor="#E2F2FF" />
              <stop offset="0.35" stopColor="#D9E8FE" />
              <stop offset="0.48" stopColor="#C7DCFE" />
              <stop offset="0.6" stopColor="#B8D5FE" />
              <stop offset="0.71" stopColor="#AACAFD" />
              <stop offset="0.85" stopColor="#A4CBFD" />
              <stop offset="1" stopColor="#A5CFFE" />
            </linearGradient>
            <linearGradient
              id={`${id}-d`}
              gradientUnits="userSpaceOnUse"
              x1="0"
              y1="11"
              x2="0"
              y2="23"
            >
              <stop offset="0" stopColor="#DEF2FF" />
              <stop offset="0.25" stopColor="#D4E6FE" />
              <stop offset="0.42" stopColor="#C8DCFE" />
              <stop offset="0.58" stopColor="#BFD6FF" />
              <stop offset="0.76" stopColor="#B1CFFF" />
              <stop offset="1" stopColor="#A2C5FF" />
            </linearGradient>
          </>
        )}

        {tier === "star" && (
          <>
            <linearGradient
              id={`${id}-v`}
              gradientUnits="userSpaceOnUse"
              x1="18.5"
              y1="0"
              x2="47.5"
              y2="0"
            >
              <stop offset="0" stopColor="#C9DCFE" />
              <stop offset="0.19" stopColor="#CAE3FE" />
              <stop offset="0.36" stopColor="#CDE7FE" />
              <stop offset="0.499" stopColor="#CDE9FF" />
              <stop offset="0.5" stopColor="#94B9F9" />
              <stop offset="0.672" stopColor="#9AC1FB" />
              <stop offset="0.845" stopColor="#A2CDFC" />
              <stop offset="1" stopColor="#A2CFFD" />
            </linearGradient>
            <linearGradient
              id={`${id}-s`}
              gradientUnits="userSpaceOnUse"
              x1="29.84"
              y1="8.5"
              x2="36.42"
              y2="23.08"
            >
              <stop offset="0" stopColor="#CCEAFF" />
              <stop offset="0.3" stopColor="#CAE4FE" />
              <stop offset="0.5" stopColor="#C4DBFD" />
              <stop offset="0.75" stopColor="#B6D4FE" />
              <stop offset="1" stopColor="#AACEFF" />
            </linearGradient>
          </>
        )}

        {tier === "wing" && (
          <>
            <linearGradient
              id={`${id}-d`}
              gradientUnits="userSpaceOnUse"
              x1="31.1"
              y1="6.53"
              x2="34.66"
              y2="21.62"
            >
              <stop offset="0" stopColor="#E2F4FF" />
              <stop offset="0.23" stopColor="#E4F2FF" />
              <stop offset="0.44" stopColor="#D7EAFE" />
              <stop offset="0.62" stopColor="#C6DEFD" />
              <stop offset="0.85" stopColor="#B8D6FF" />
              <stop offset="1" stopColor="#B6D4FF" />
            </linearGradient>
            <linearGradient
              id={`${id}-wl`}
              gradientUnits="userSpaceOnUse"
              x1="16"
              y1="17"
              x2="31.37"
              y2="41.59"
            >
              <stop offset="0" stopColor="#DFF4FF" />
              <stop offset="0.12" stopColor="#E2F0FD" />
              <stop offset="0.23" stopColor="#DDECFF" />
              <stop offset="0.33" stopColor="#D9ECFE" />
              <stop offset="0.43" stopColor="#D5E9FE" />
              <stop offset="0.54" stopColor="#CAE2FF" />
              <stop offset="0.64" stopColor="#B5D3FF" />
              <stop offset="0.75" stopColor="#A0C0FE" />
              <stop offset="0.85" stopColor="#9AB9FE" />
              <stop offset="1" stopColor="#98B8FE" />
            </linearGradient>
            <linearGradient
              id={`${id}-wr`}
              gradientUnits="userSpaceOnUse"
              x1="49"
              y1="16.5"
              x2="35.67"
              y2="41.11"
            >
              <stop offset="0" stopColor="#93B6FD" />
              <stop offset="0.25" stopColor="#93B5FE" />
              <stop offset="0.37" stopColor="#9DBFFE" />
              <stop offset="0.48" stopColor="#A5C7FD" />
              <stop offset="0.58" stopColor="#AED0FF" />
              <stop offset="0.69" stopColor="#B8D6FF" />
              <stop offset="0.8" stopColor="#C3DCFE" />
              <stop offset="0.91" stopColor="#CCE5FF" />
              <stop offset="1" stopColor="#D0E9FF" />
            </linearGradient>
          </>
        )}
      </defs>

      <rect
        x="0"
        y="0"
        width="108"
        height="48"
        rx="24"
        ry="24"
        fill={`url(#${id}-bg)`}
        fillOpacity={bgOpacity}
      />

      {tier === "chevron" && (
        <>
          <path
            d="M 18.5 13.4 L 19.4 13.4 L 24.4 18.4 L 24.4 23.3 L 32.95 31.85 L 41.5 23.3 L 41.5 18.4 L 46.5 13.4 L 47.4 13.4 L 47.4 25.7 L 32.95 39.6 L 18.5 25.7 Z"
            fill={`url(#${id}-v)`}
          />
          <path
            d="M 32.95 10.9 L 37.75 16 Q 38.15 16.4 37.75 16.8 L 33.25 22.35 Q 32.95 22.7 32.65 22.35 L 28.15 16.8 Q 27.75 16.4 28.15 16 Z"
            fill={`url(#${id}-d)`}
          />
        </>
      )}

      {tier === "star" && (
        <>
          <path
            d="M 18.5 19 L 19.1 19 L 32.95 32.85 L 46.8 19 L 47.4 19 L 47.4 27.15 L 32.95 41.6 L 18.5 27.15 Z"
            fill={`url(#${id}-v)`}
          />
          <path
            d="M 32.95 7.1 Q 35.55 13 41.4 15.7 Q 33.45 20.05 32.95 24.3 Q 32.45 20.05 24.5 15.7 Q 30.35 13 32.95 7.1 Z"
            fill={`url(#${id}-s)`}
          />
        </>
      )}

      {tier === "wing" && (
        <>
          <path
            d="M 32.95 5.8 Q 35.5 12.7 41.5 14.6 Q 35.5 18 32.95 23.6 Q 30.4 18 24.4 14.6 Q 30.4 12.7 32.95 5.8 Z"
            fill={`url(#${id}-d)`}
          />
          <path
            d="M 15.7 15.85 L 18.1 17.5 L 26.2 22.5 L 32 33 L 32 41.4 C 27.8 36.6 25.4 31.5 24.1 28.6 L 19.9 28.6 C 17.3 27.7 15.6 26.5 15.2 24.6 L 15.2 16.6 Z"
            fill={`url(#${id}-wl)`}
          />
          <path
            d="M 50.2 15.85 L 47.8 17.5 L 39.7 22.5 L 33.9 33 L 33.9 41.4 C 38.1 36.6 40.5 31.5 41.8 28.6 L 46 28.6 C 48.6 27.7 50.3 26.5 50.7 24.6 L 50.7 16.6 Z"
            fill={`url(#${id}-wr)`}
          />
        </>
      )}

      <text
        x="75"
        y="36"
        textAnchor="middle"
        fontFamily="Arial, Helvetica, sans-serif"
        fontWeight="700"
        fontSize="33"
        fill="#F4FBFF"
        fillOpacity="0.98"
      >
        {lv}
      </text>
    </svg>
  );
}
