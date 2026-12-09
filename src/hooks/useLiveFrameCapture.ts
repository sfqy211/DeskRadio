import { useRef } from "react";
import Mpegts from "mpegts.js";
import { captureLiveFrame, type MpegtsLike } from "@danmaku-kit/ui";
import { useTauriEvent } from "@/hooks/useTauriEvent";
import { tauriCommands } from "@/lib/tauri";

/**
 * AI 抓帧请求。Rust 侧已把视频流注册到本地代理，前端只负责用隐藏 video
 * 解码一帧并回传；真正的解码/截帧逻辑在共享包 @danmaku-kit/ui 里，
 * 未来的网页端可以复用同一条实现。
 */
interface LiveFrameRequest {
  requestId: string;
  proxyUrl: string;
  maxWidth: number;
  timeoutMs: number;
}

/** 全局挂载：主窗与弹幕窗都监听，Rust 只定向发到其中一个窗口。 */
export function useLiveFrameCapture() {
  const busyRef = useRef(false);

  useTauriEvent<LiveFrameRequest>("live-frame-request", (request) => {
    if (busyRef.current) {
      // 正常不会出现：Rust 侧用 live_frame_lock 串行化了请求。
      void tauriCommands.ai
        .liveFrameFailed(request.requestId, "上一次画面抓取尚未结束")
        .catch(() => undefined);
      return;
    }

    busyRef.current = true;
    void captureLiveFrame({
      streamUrl: request.proxyUrl,
      mpegts: Mpegts as unknown as MpegtsLike,
      maxWidth: request.maxWidth,
      timeoutMs: request.timeoutMs
    })
      .then((frame) =>
        tauriCommands.ai.submitLiveFrame(
          request.requestId,
          frame.imageBase64,
          frame.width,
          frame.height
        )
      )
      .catch((error: unknown) => {
        const message = error instanceof Error ? error.message : String(error);
        return tauriCommands.ai.liveFrameFailed(request.requestId, message);
      })
      .catch(() => {
        // 窗口关闭/请求已超时时 Rust 侧可能已丢弃该 id，忽略回传失败
      })
      .finally(() => {
        busyRef.current = false;
      });
  }, { onReady: tauriCommands.app.mainWindowEventsReady });
}
