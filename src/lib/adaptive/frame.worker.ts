import { createFrameProcessor } from "./frame";
import type { BackgroundGrid } from "../background-theme";

const processFrame = createFrameProcessor();
self.onmessage = ({ data }: MessageEvent<BackgroundGrid>) => {
  const frame = processFrame(data);
  self.postMessage(frame, { transfer: frame ? [frame.rgba.buffer, frame.mask.buffer] : [] });
};
