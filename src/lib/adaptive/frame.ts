import { luminance, type BackgroundGrid, type BackgroundTheme } from "../background-theme";

interface FilteredSample extends BackgroundTheme {
  grid: BackgroundGrid;
}

export interface BackgroundFrame {
  theme: BackgroundTheme;
  largeChange: boolean;
  columns: number;
  rows: number;
  rgba: Uint8ClampedArray<ArrayBuffer>;
  mask: Uint8Array<ArrayBuffer>;
  // 字色图每格细分为 4 × 4，逐行排列。
  ink: string;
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
  // 平均色只给菜单和原生控件提供基础主题。窗口本身始终按网格绘制。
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
// 合成器再双线性放大到实际窗口大小，整个过程不需要逐屏幕像素重绘。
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

export const INK_SCALE = 4;

// CSS 字形裁剪只需要两种字色。使用单色 BMP，避免每帧回读 Canvas、压缩 PNG。
// 每行按 4 字节对齐，负高度表示从上到下。64×64 格的最大位图只有 8254 字节。
function inkImage(mask: Uint8Array, width: number, height: number) {
  if (mask.every(value => value === mask[0])) {
    const ink = mask[0] ? "white" : "black";
    return `linear-gradient(${ink}, ${ink})`;
  }
  const stride = Math.ceil(width / 32) * 4;
  const offset = 14 + 40 + 8; // 文件头、信息头、黑白调色板
  const bmp = new Uint8Array(offset + stride * height);
  const view = new DataView(bmp.buffer);
  bmp.set([0x42, 0x4d]);
  view.setUint32(2, bmp.length, true);
  view.setUint32(10, offset, true);
  view.setUint32(14, 40, true);
  view.setInt32(18, width, true);
  view.setInt32(22, -height, true);
  view.setUint16(26, 1, true);
  view.setUint16(28, 1, true);
  bmp.set([255, 255, 255], offset - 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (mask[y * width + x]) bmp[offset + y * stride + (x >> 3)] |= 128 >> (x & 7);
    }
  }
  return `url("data:image/bmp;base64,${btoa(String.fromCharCode(...bmp))}")`;
}

// 在小网格上双线性插值。字色与 CSS 放大后的底图共用像素中心和边缘规则。
function contrastMask(rgba: Uint8ClampedArray, columns: number, rows: number) {
  const width = columns * INK_SCALE, height = rows * INK_SCALE;
  const mask = new Uint8Array(width * height);
  const pixel = new Uint8ClampedArray(3);
  for (let y = 0; y < height; y++) {
    const sy = Math.max(0, (y + 0.5) / INK_SCALE - 0.5);
    const y0 = Math.floor(sy), y1 = Math.min(y0 + 1, rows - 1);
    const fy = sy - y0;
    for (let x = 0; x < width; x++) {
      const sx = Math.max(0, (x + 0.5) / INK_SCALE - 0.5);
      const x0 = Math.floor(sx), x1 = Math.min(x0 + 1, columns - 1);
      const fx = sx - x0;
      for (let c = 0; c < 3; c++) {
        const top = rgba[(y0 * columns + x0) * 4 + c] * (1 - fx) + rgba[(y0 * columns + x1) * 4 + c] * fx;
        const bottom = rgba[(y1 * columns + x0) * 4 + c] * (1 - fx) + rgba[(y1 * columns + x1) * 4 + c] * fx;
        pixel[c] = top * (1 - fy) + bottom * fy;
      }
      mask[y * width + x] = luminance(pixel[0], pixel[1], pixel[2]) < 0.179 ? 1 : 0;
    }
  }
  return { mask, ink: inkImage(mask, width, height) };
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
    const rgba = new Uint8ClampedArray(columns * rows * 4);
    for (let i = 0; i < columns * rows; i++) {
      const offset = i * 3;
      const gray = pixels[offset] * 0.299 + pixels[offset + 1] * 0.587 + pixels[offset + 2] * 0.114;
      for (let c = 0; c < 3; c++) rgba[i * 4 + c] = pixels[offset + c] * 0.7 + gray * 0.3;
      rgba[i * 4 + 3] = 255;
    }
    return { columns, rows, largeChange, rgba, theme: { color: next.color, mode: next.mode }, ...contrastMask(rgba, columns, rows) };
  };
}
