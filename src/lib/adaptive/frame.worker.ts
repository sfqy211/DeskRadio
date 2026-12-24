import { createFrameProcessor } from "./frame";
import type { BackgroundGrid } from "../background-theme";

let processFrame = createFrameProcessor();
self.onmessage = ({ data }: MessageEvent<BackgroundGrid | null>) => {
  if (!data) {
    processFrame = createFrameProcessor();
    return;
  }
  const frame = processFrame(data);
  self.postMessage(frame, { transfer: frame ? [frame.lightness.buffer] : [] });
};
