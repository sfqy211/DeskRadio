import { hexToRgbTriplet } from "./brand-theme";

type RGB = [number, number, number];

export interface BackgroundGrid {
  columns: number;
  rows: number;
  rgb: number[];
}

export interface BackgroundTheme {
  color: RGB;
  mode: "light" | "dark";
}

function mix(a: RGB, b: RGB, amount: number): RGB {
  return a.map((value, i) => Math.round(value + (b[i] - value) * amount)) as RGB;
}

function hex(rgb: RGB) {
  return "#" + rgb.map(value => value.toString(16).padStart(2, "0")).join("");
}

// 在 sRGB 线性空间计算相对亮度，避免把饱和的绿、蓝误判为同样明亮。
const linear = Float32Array.from({ length: 256 }, (_, i) => {
  const c = i / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
});

export function luminance(r: number, g: number, b: number) {
  return 0.2126 * linear[r] + 0.7152 * linear[g] + 0.0722 * linear[b];
}

export function backgroundPalette(theme: BackgroundTheme, baseAccent: string, contrast: number, opacity: number) {
  const { color, mode } = theme;
  const dark = mode === "dark";
  const black: RGB = [0, 0, 0], white: RGB = [255, 255, 255];
  const ink = dark ? white : black;
  const [r, g, b] = color;
  const gray = Math.round(0.299 * r + 0.587 * g + 0.114 * b);
  // 保留环境色，压低大面积底色的饱和度，并给中间亮度的背景留出文字对比度。
  const tint = mix(color, [gray, gray, gray], 0.35);
  const background = mix(tint, dark ? black : white, 0.34);
  const card = mix(background, ink, 0.055);
  // 菜单、输入框等共用固定底色，以画面均色估计透明叠加后的对比度。
  const composite = mix(color, background, opacity / 100);
  const surfaceLight = (dark ? Math.max : Math.min)(luminance(...card), luminance(...composite)) + 0.05;

  // 正文、辅助文字和强调色都用于小字号，尽量保留原色相。
  function readable(candidate: RGB): RGB {
    for (let step = 0; step <= 20; step++) {
      const adjusted = mix(candidate, ink, step / 20);
      const light = luminance(...adjusted) + 0.05;
      if ((dark ? light / surfaceLight : surfaceLight / light) >= 4.5) return adjusted;
    }
    return ink;
  }

  // 无彩背景沿用用户主题色，环境色越鲜明，强调色越接近它。独立强调色由窗口单独覆盖。
  const foreground = readable(mix(ink, tint, 0.1));
  const chroma = Math.max(...color) - Math.min(...color);
  const base = hexToRgbTriplet(baseAccent).split(" ").map(Number) as RGB;
  const accent = mix(base, color, Math.min(1, chroma / 36));
  return {
    background: hex(background),
    card: hex(card),
    foreground: hex(foreground),
    muted: hex(readable(mix(background, foreground, 0.56 + contrast * 0.003))),
    accent: hex(readable(accent)),
  };
}
