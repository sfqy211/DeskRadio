import { luminance, type BackgroundGrid, type BackgroundTheme } from "../background-theme";

interface FilteredSample extends BackgroundTheme {
  grid: BackgroundGrid;
}

export interface BackgroundFrame {
  theme: BackgroundTheme;
  largeChange: boolean;
  columns: number;
  rows: number;
  lightness: Float32Array<ArrayBuffer>;
}

type RGB = BackgroundTheme["color"];

export function filterSample(previous: FilteredSample | null, sample: BackgroundGrid): FilteredSample | null {
  const { columns, rows, rgb } = sample;
  if (columns < 1 || rows < 1 || columns > 64 || rows > 64 || rgb.length !== columns * rows * 3) return previous;
  // 分格做时间平滑。窗口尺寸变化时重新对齐，不能把旧行列的颜色带到新位置。
  const before = previous?.grid;
  const sameSize = before && before.columns === columns && before.rows === rows;
  const sum: RGB = [0, 0, 0];
  let changed = !sameSize;
  const filtered = rgb.map((value, i) => {
    const old = sameSize ? before.rgb[i] : value;
    const delta = Math.abs(value - old);
    if (delta > 3) changed = true;
    const next = delta <= 3 ? old : Math.round(old + (value - old) * (delta > 64 ? 0.86 : 0.5));
    sum[i % 3] += next;
    return next;
  });
  if (!changed) return previous;
  // 平均色只给菜单和原生控件提供基础主题。窗口底色由系统合成器实时处理。
  const color = sum.map(value => Math.round(value / (columns * rows))) as RGB;
  const grid = { columns, rows, rgb: filtered };
  if (previous && color.every((v, i) => Math.abs(v - previous.color[i]) <= 3)) {
    return { ...previous, grid };
  }
  // 深浅标志只决定文字明暗方向和原生控件样式。黑白文字等对比度点约为 0.179。
  const lightness = luminance(...color);
  const threshold = previous ? (previous.mode === "dark" ? 0.205 : 0.155) : 0.179;
  return { grid, color, mode: lightness < threshold ? "dark" : "light" };
}

// 在小网格上做可分离的高斯近似，边缘重复最近颜色，避免四周出现暗边。
// 这里只估计毛玻璃下的亮度，不生成背景图或字形遮罩。
function smoothGrid({ columns, rows, rgb }: BackgroundGrid) {
  const pixels = new Uint8ClampedArray(rgb.length);
  const horizontal = new Float32Array(rgb.length);
  const weights = [1, 4, 6, 4, 1];
  for (let y = 0; y < rows; y++) {
    for (let x = 0; x < columns; x++) {
      const dest = (y * columns + x) * 3;
      for (let k = -2; k <= 2; k++) {
        const src = (y * columns + Math.max(0, Math.min(columns - 1, x + k))) * 3;
        for (let c = 0; c < 3; c++) horizontal[dest + c] += rgb[src + c] * weights[k + 2] / 16;
      }
    }
  }
  for (let y = 0; y < rows; y++) {
    for (let x = 0; x < columns; x++) {
      const dest = (y * columns + x) * 3;
      for (let c = 0; c < 3; c++) {
        let sum = 0;
        for (let k = -2; k <= 2; k++) {
          const src = (Math.max(0, Math.min(rows - 1, y + k)) * columns + x) * 3;
          sum += horizontal[src + c] * weights[k + 2];
        }
        pixels[dest + c] = sum / 16;
      }
    }
  }
  return pixels;
}

export function createFrameProcessor() {
  let previous: FilteredSample | null = null;
  return (sample: BackgroundGrid): BackgroundFrame | null => {
    const next = filterSample(previous, sample);
    if (!next || next === previous) return null;
    const before = previous?.grid;
    let largeChange = !before || before.columns !== sample.columns || before.rows !== sample.rows;
    if (before && !largeChange) {
      let difference = 0;
      for (let i = 0; i < sample.rgb.length; i++) difference += Math.abs(sample.rgb[i] - before.rgb[i]);
      largeChange = difference > sample.rgb.length * 65;
    }
    previous = next;
    const { columns, rows } = next.grid;
    const pixels = smoothGrid(next.grid);
    const lightness = new Float32Array(columns * rows);
    for (let i = 0; i < lightness.length; i++) {
      const offset = i * 3;
      lightness[i] = luminance(pixels[offset], pixels[offset + 1], pixels[offset + 2]);
    }
    return { columns, rows, largeChange, lightness, theme: { color: next.color, mode: next.mode } };
  };
}
