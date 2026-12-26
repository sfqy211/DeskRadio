import { luminance, type BackgroundGrid, type BackgroundTheme } from "../background-theme";

interface FilteredSample extends BackgroundTheme {
  grid: BackgroundGrid;
}

export interface BackgroundFrame {
  theme: BackgroundTheme;
  largeChange: boolean;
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
  // 亮底占明显多数才切到黑字，明暗各半时优先白字。用不同的进入和退出
  // 阈值，防止拖过分界线或视频亮度小幅波动时整个窗口反复闪烁。
  const count = columns * rows;
  let bright = 0;
  for (let i = 0; i < filtered.length; i += 3) {
    if (luminance(filtered[i], filtered[i + 1], filtered[i + 2]) >= 0.24) bright++;
  }
  const threshold = previous?.mode === "light" ? 0.62 : 0.72;
  const mode = bright / count >= threshold ? "light" : "dark";
  const color = sum.map(value => Math.round(value / count)) as RGB;
  return { grid: { columns, rows, rgb: filtered }, color, mode };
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
    return { largeChange, theme: { color: next.color, mode: next.mode } };
  };
}
