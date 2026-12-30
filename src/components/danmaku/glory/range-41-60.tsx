/**
 * 荣耀等级 41-60 级矢量徽章（108x48 胶囊）。
 *
 * 41-49：蓝白四芒星 + 双翼；
 * 50-59：紫色底、薰衣草白折角翼形徽记（50 起换色）；
 * 60：洋红紫底、星形与双翼新增外侧羽片与分面高光。
 */
export function GloryLevelSvg({ level, height }: { level: number; height: number }) {
  const lv = Math.min(60, Math.max(41, Math.round(level)));

  if (lv <= 49) {
    return (
      <svg
        viewBox="0 0 108 48"
        width={(height * 108) / 48}
        height={height}
        style={{ display: "block", flex: "none", overflow: "visible" }}
      >
        <defs>
          <linearGradient
            id={`glory-${lv}-star`}
            gradientUnits="userSpaceOnUse"
            x1="33"
            y1="6.2"
            x2="33"
            y2="23.3"
          >
            <stop offset="0" stopColor="#F6FCFF" />
            <stop offset="0.2" stopColor="#ECF6FF" />
            <stop offset="0.45" stopColor="#DBEBFF" />
            <stop offset="0.7" stopColor="#BED9FF" />
            <stop offset="1" stopColor="#B0D0FF" />
          </linearGradient>
          <linearGradient
            id={`glory-${lv}-wing-left`}
            gradientUnits="userSpaceOnUse"
            x1="17"
            y1="15"
            x2="29"
            y2="42"
          >
            <stop offset="0" stopColor="#F6FAFF" />
            <stop offset="0.15" stopColor="#EFF5FF" />
            <stop offset="0.35" stopColor="#DDEBFF" />
            <stop offset="0.55" stopColor="#C6E0FF" />
            <stop offset="0.72" stopColor="#ADCDFF" />
            <stop offset="0.88" stopColor="#96B9FA" />
            <stop offset="1" stopColor="#8FB2F3" />
          </linearGradient>
          <linearGradient
            id={`glory-${lv}-wing-right`}
            gradientUnits="userSpaceOnUse"
            x1="48.5"
            y1="16"
            x2="35"
            y2="39.5"
          >
            <stop offset="0" stopColor="#90B2FF" />
            <stop offset="0.18" stopColor="#93B4FF" />
            <stop offset="0.38" stopColor="#9DC0FF" />
            <stop offset="0.6" stopColor="#AECFFF" />
            <stop offset="0.82" stopColor="#BDD8FF" />
            <stop offset="1" stopColor="#C9DFFF" />
          </linearGradient>
        </defs>

        <rect x="0" y="0" width="108" height="48" rx="24" fill="#435ECE" fillOpacity="0.698" />

        <path
          d="M 31.4 41.35 C 30.4 39.8 29.5 37.5 27.5 35.3 C 26 32.8 25 30.7 23.6 28.9 L 19.9 28.55 C 17.5 27.7 15.8 26.5 15.15 24.8 L 15.1 16.9 C 15.1 16.15 15.45 16.05 15.9 16.35 C 17.5 17.35 20 17.9 22.3 19.7 C 24.4 21.3 25.9 22.9 26.4 24.35 C 26.6 25.05 27.3 25.6 27.9 26.6 C 28.25 27.2 28.3 27.8 28.7 28.5 C 29.35 29.6 30.2 30.8 31.95 32.55 L 31.95 40.4 C 31.95 40.95 31.75 41.3 31.4 41.35 Z"
          fill={`url(#glory-${lv}-wing-left)`}
        />
        <path
          d="M 34.6 41.35 C 35.6 39.8 36.5 37.5 38.5 35.3 C 40 32.8 41 30.7 42.4 28.9 L 46.1 28.55 C 48.5 27.7 50.2 26.5 50.85 24.8 L 50.9 16.9 C 50.9 16.15 50.55 16.05 50.1 16.35 C 48.5 17.35 46 17.9 43.7 19.7 C 41.6 21.3 40.1 22.9 39.6 24.35 C 39.4 25.05 38.7 25.6 38.1 26.6 C 37.75 27.2 37.7 27.8 37.3 28.5 C 36.65 29.6 35.8 30.8 34.05 32.55 L 34.05 40.4 C 34.05 40.95 34.25 41.3 34.6 41.35 Z"
          fill={`url(#glory-${lv}-wing-right)`}
        />
        <path
          d="M 32.45 5.95 C 32.8 9.9 34.4 13 37 14.05 C 38.5 14.45 40 14.55 41.15 14.55 L 41.15 15.65 C 39.8 15.65 38.3 15.75 36.9 16.1 C 34.3 16.85 32.8 19.5 32.45 23.55 C 32.1 19.5 30.7 16.85 28.1 16.1 C 26.7 15.75 25.2 15.65 24.15 15.65 L 24.15 14.55 C 25.2 14.55 26.7 14.45 28.1 14.05 C 30.7 13 32.1 9.9 32.45 5.95 Z"
          fill={`url(#glory-${lv}-star)`}
        />

        <text
          x="75"
          y="36"
          textAnchor="middle"
          fontFamily="Arial, Helvetica, sans-serif"
          fontWeight={700}
          fontSize={33}
          letterSpacing="0.5"
          fill="#F6F8FF"
          fillOpacity="0.988"
        >
          {lv}
        </text>
      </svg>
    );
  }

  if (lv <= 59) {
    return (
      <svg
        viewBox="0 0 108 48"
        width={(height * 108) / 48}
        height={height}
        style={{ display: "block", flex: "none", overflow: "visible" }}
      >
        <defs>
          <linearGradient
            id={`glory-${lv}-star`}
            gradientUnits="userSpaceOnUse"
            x1="26.5"
            y1="8"
            x2="40"
            y2="21.5"
          >
            <stop offset="0" stopColor="#F4EDFF" />
            <stop offset="0.35" stopColor="#E9DDFF" />
            <stop offset="0.7" stopColor="#D8C1FF" />
            <stop offset="1" stopColor="#C5A8FF" />
          </linearGradient>
          <linearGradient
            id={`glory-${lv}-wing-left`}
            gradientUnits="userSpaceOnUse"
            x1="16.5"
            y1="31"
            x2="30"
            y2="19"
          >
            <stop offset="0" stopColor="#BEA1F1" />
            <stop offset="0.35" stopColor="#D4B8F9" />
            <stop offset="0.65" stopColor="#EBD5FE" />
            <stop offset="1" stopColor="#FFF0FF" />
          </linearGradient>
          <linearGradient
            id={`glory-${lv}-wing-right`}
            gradientUnits="userSpaceOnUse"
            x1="49.5"
            y1="31"
            x2="36"
            y2="19"
          >
            <stop offset="0" stopColor="#BEA1F1" />
            <stop offset="0.35" stopColor="#D4B8F9" />
            <stop offset="0.65" stopColor="#EBD5FE" />
            <stop offset="1" stopColor="#FFF0FF" />
          </linearGradient>
        </defs>

        <rect x="0" y="0" width="108" height="48" rx="24" fill="#5845CB" fillOpacity="0.8" />

        <path
          d="M 31.5 41.25 C 29.9 39.3 28.9 37.3 26.8 34.9 L 23.25 31.1 L 23.25 27.05 L 15.1 18.95 L 15.1 11.75 C 15.1 11.05 15.45 10.85 15.95 11.3 C 16.85 12.15 17.65 13.05 18.45 13.35 C 22.3 16.55 25.5 19.6 28.2 22.85 L 28.2 24.65 C 28.2 24.85 27.95 25 27.3 25.15 C 26.95 25.25 26.9 25.55 26.9 25.9 L 26.9 26.75 C 26.9 27.15 27 27.35 27.15 27.5 C 27.15 28 27.55 28.3 28.2 28.5 C 28.9 28.75 29.4 29.1 29.85 29.6 C 30.4 30.15 30.9 30.75 31.95 31.9 L 31.95 40.35 C 31.95 40.85 31.8 41.15 31.5 41.25 Z"
          fill={`url(#glory-${lv}-wing-left)`}
        />
        <path
          d="M 34.5 41.25 C 36.1 39.3 37.1 37.3 39.2 34.9 L 42.75 31.1 L 42.75 27.05 L 50.9 18.95 L 50.9 11.75 C 50.9 11.05 50.55 10.85 50.05 11.3 C 49.15 12.15 48.35 13.05 47.55 13.35 C 43.7 16.55 40.5 19.6 37.8 22.85 L 37.8 24.65 C 37.8 24.85 38.05 25 38.7 25.15 C 39.05 25.25 39.1 25.55 39.1 25.9 L 39.1 26.75 C 39.1 27.15 39 27.35 38.85 27.5 C 38.85 28 38.45 28.3 37.8 28.5 C 37.1 28.75 36.6 29.1 36.15 29.6 C 35.6 30.15 35.1 30.75 34.05 31.9 L 34.05 40.35 C 34.05 40.85 34.2 41.15 34.5 41.25 Z"
          fill={`url(#glory-${lv}-wing-right)`}
        />
        <path
          d="M 32.85 5.9 C 33.1 9.5 34.5 12.1 37 13.25 C 38.4 13.65 39.9 13.9 41.15 14.05 L 41.15 15.35 C 39.8 15.5 38.3 15.7 36.9 15.95 C 34.5 16.75 33.2 19.1 33 22.3 C 32.8 19.1 31.4 16.75 28.9 15.95 C 27.5 15.7 26.1 15.5 24.85 15.35 L 24.85 14.05 C 26.1 13.9 27.6 13.65 28.9 13.25 C 31.4 12.1 32.6 9.5 32.85 5.9 Z"
          fill={`url(#glory-${lv}-star)`}
        />

        <text
          x="75"
          y="36"
          textAnchor="middle"
          fontFamily="Arial, Helvetica, sans-serif"
          fontWeight={700}
          fontSize={33}
          letterSpacing="0.5"
          fill="#F8F6FF"
          fillOpacity="0.988"
        >
          {lv}
        </text>
      </svg>
    );
  }

  return (
    <svg
      viewBox="0 0 108 48"
      width={(height * 108) / 48}
      height={height}
      style={{ display: "block", flex: "none", overflow: "visible" }}
    >
      <defs>
        <linearGradient
          id={`glory-${lv}-star-left`}
          gradientUnits="userSpaceOnUse"
          x1="33.1"
          y1="5"
          x2="32.8"
          y2="21.4"
        >
          <stop offset="0" stopColor="#FCDDFF" />
          <stop offset="0.45" stopColor="#F8D4FF" />
          <stop offset="1" stopColor="#DAB8FF" />
        </linearGradient>
        <linearGradient
          id={`glory-${lv}-star-right`}
          gradientUnits="userSpaceOnUse"
          x1="33.4"
          y1="11.5"
          x2="41.8"
          y2="14.3"
        >
          <stop offset="0" stopColor="#C5A3F0" />
          <stop offset="0.5" stopColor="#CDA9EC" />
          <stop offset="1" stopColor="#E8C6FF" />
        </linearGradient>
        <linearGradient
          id={`glory-${lv}-wing-left`}
          gradientUnits="userSpaceOnUse"
          x1="16.5"
          y1="29"
          x2="28"
          y2="21"
        >
          <stop offset="0" stopColor="#B894E8" />
          <stop offset="0.18" stopColor="#BD99EA" />
          <stop offset="0.27" stopColor="#D4B0F5" />
          <stop offset="0.37" stopColor="#FAD8FF" />
          <stop offset="0.63" stopColor="#FFE9FF" />
          <stop offset="1" stopColor="#FFF4FF" />
        </linearGradient>
        <linearGradient
          id={`glory-${lv}-wing-right`}
          gradientUnits="userSpaceOnUse"
          x1="49.5"
          y1="29"
          x2="38"
          y2="21"
        >
          <stop offset="0" stopColor="#BC98E9" />
          <stop offset="0.18" stopColor="#C09CEB" />
          <stop offset="0.27" stopColor="#DAB6F6" />
          <stop offset="0.37" stopColor="#FAD8FF" />
          <stop offset="0.63" stopColor="#FFE9FF" />
          <stop offset="1" stopColor="#FFF4FF" />
        </linearGradient>
      </defs>

      <rect x="0" y="0" width="108" height="48" rx="24" fill="#6C40C1" fillOpacity="0.8" />

      <path
        d="M 31.4 44.25 C 30.3 43.2 29.6 42.65 28.9 42 C 27.4 40.9 26.1 39.5 25 38 C 24.1 36.8 23.4 35.6 22.9 34.75 C 22 34.7 20.7 33.8 19.6 32.5 C 19.3 32 19.15 31.6 19.15 31.2 L 19.15 24.95 L 22.7 28 L 23.25 27.05 C 22.9 26.35 22.6 25.9 22 25.4 C 19.8 23.5 17.2 21 15.15 18.95 L 15.15 11.85 C 15.15 11.15 15.5 10.95 16.05 11.45 C 17.2 12.55 18.5 14.2 20.2 15.3 L 20.45 15.5 L 28.35 22.95 L 28.35 23.35 C 28.35 23.85 28.1 24.1 27.5 24.35 C 27 24.55 26.9 24.85 26.9 25.25 L 26.9 28.25 C 26.9 28.65 27.05 29 27.4 29.35 L 29.05 30.75 C 29.3 31 29.5 31.35 29.65 31.75 L 30.1 32.7 L 30.1 36.45 C 30.1 36.85 30.3 37.25 30.65 37.6 L 31.15 38.05 L 31.15 41.45 C 31.15 41.85 31.35 42.25 31.65 42.55 L 32 42.9 Z"
        fill={`url(#glory-${lv}-wing-left)`}
      />
      <path
        d="M 34.6 44.25 C 35.7 43.2 36.4 42.65 37.1 42 C 38.6 40.9 39.9 39.5 41 38 C 41.9 36.8 42.6 35.6 43.1 34.75 C 44 34.7 45.3 33.8 46.4 32.5 C 46.7 32 46.85 31.6 46.85 31.2 L 46.85 24.95 L 43.3 28 L 42.75 27.05 C 43.1 26.35 43.4 25.9 44 25.4 C 46.2 23.5 48.8 21 50.85 18.95 L 50.85 11.85 C 50.85 11.15 50.5 10.95 49.95 11.45 C 48.8 12.55 47.5 14.2 45.8 15.3 L 45.55 15.5 L 37.65 22.95 L 37.65 23.35 C 37.65 23.85 37.9 24.1 38.5 24.35 C 39 24.55 39.1 24.85 39.1 25.25 L 39.1 28.25 C 39.1 28.65 38.95 29 38.6 29.35 L 36.95 30.75 C 36.7 31 36.5 31.35 36.35 31.75 L 35.9 32.7 L 35.9 36.45 C 35.9 36.85 35.7 37.25 35.35 37.6 L 34.85 38.05 L 34.85 41.45 C 34.85 41.85 34.65 42.25 34.35 42.55 L 34 42.9 Z"
        fill={`url(#glory-${lv}-wing-right)`}
      />
      <path
        d="M 33 4.7 C 32.8 8.2 30.8 11.2 27.6 12.4 C 26.6 12.75 25.2 12.95 23.85 13.2 L 23.85 13.55 C 25.3 13.9 26.8 14.3 28 14.75 C 31 15.8 32.5 18.2 33 21.1 Z"
        fill={`url(#glory-${lv}-star-left)`}
      />
      <path
        d="M 33 4.7 C 33.2 8.2 35.2 11.2 38.4 12.4 C 39.4 12.75 40.8 12.95 42.15 13.2 L 42.15 13.55 C 40.7 13.9 39.2 14.3 38 14.75 C 35 15.8 33.5 18.2 33 21.1 Z"
        fill={`url(#glory-${lv}-star-right)`}
      />

      <text
        x="75"
        y="36"
        textAnchor="middle"
        fontFamily="Arial, Helvetica, sans-serif"
        fontWeight={700}
        fontSize={33}
        letterSpacing="0.5"
        fill="#FFFAFF"
        fillOpacity="0.988"
      >
        {lv}
      </text>
    </svg>
  );
}
