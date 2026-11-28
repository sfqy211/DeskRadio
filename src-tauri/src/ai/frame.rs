//! 实时画面抓帧通道：Rust 侧发起请求 → 前端隐藏 video 解码 → 回传 JPEG。
//!
//! 与 [`crate::ai::confirm`] 同一套「登记 → emit → 命令唤醒」模式：
//! 工具层登记一个 waiter，向弹幕窗（或主窗）发 `live-frame-request`，
//! 前端把帧以 base64 交回 `ai_submit_live_frame`。超时判断留在工具层，
//! 本模块只负责登记、唤醒与清理，避免两处都算超时。

use base64::Engine;
use std::collections::HashMap;
use tokio::sync::oneshot;

/// 前端抓帧成功后回传的画面。
#[derive(Debug, Clone)]
pub struct LiveFrameCapture {
    /// 纯 base64（不带 `data:image/...;base64,` 前缀）
    pub image_base64: String,
    pub width: u32,
    pub height: u32,
}

/// 发给前端的抓帧请求。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveFrameRequest {
    pub request_id: String,
    /// 本地 `/live-video` 代理 URL（已带 CDN Referer 转发）
    pub proxy_url: String,
    /// 最长边限制；前端按比例缩放
    pub max_width: u32,
    /// 前端自检超时，略短于 Rust 侧等待时间，便于前端先回传错误
    pub timeout_ms: u64,
}

/// 抓帧等待注册表（存于 AppState）。
#[derive(Default)]
pub struct FrameRegistry {
    waiters: HashMap<String, oneshot::Sender<Result<LiveFrameCapture, String>>>,
}

impl FrameRegistry {
    /// 登记一次抓帧等待。重复 id 会让旧等待方收到 Err。
    pub fn register(&mut self, id: String) -> oneshot::Receiver<Result<LiveFrameCapture, String>> {
        let (sender, receiver) = oneshot::channel();
        self.waiters.insert(id, sender);
        receiver
    }

    /// 前端交回结果：唤醒等待方。返回 false 表示该 id 已超时/不存在。
    pub fn resolve(
        &mut self,
        id: &str,
        outcome: Result<LiveFrameCapture, String>,
    ) -> bool {
        match self.waiters.remove(id) {
            Some(sender) => sender.send(outcome).is_ok(),
            None => false,
        }
    }

    /// 超时清理。
    pub fn discard(&mut self, id: &str) {
        self.waiters.remove(id);
    }
}

/// 生成一个短 id，用于关联抓帧请求与回传结果。
pub fn new_frame_request_id() -> String {
    format!(
        "frame-{}",
        uuid::Uuid::new_v4()
            .simple()
            .to_string()
            .chars()
            .take(12)
            .collect::<String>()
    )
}

/// 校验前端回传的 JPEG：必须是完整 base64、可解码、有 JPEG 头尾，尺寸合理。
///
/// 前端已经缩放过；这里再做一次护栏，防止异常页面/第三方窗口往 IPC 里灌大图。
pub fn validate_captured_frame(
    image_base64: &str,
    width: u32,
    height: u32,
) -> Result<LiveFrameCapture, String> {
    const MAX_BYTES: usize = 4 * 1024 * 1024;
    if image_base64.is_empty() {
        return Err("画面数据为空".to_string());
    }
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
        return Err(format!("画面尺寸异常：{width}×{height}"));
    }

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(image_base64)
        .map_err(|error| format!("画面 base64 解码失败：{error}"))?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("画面过大：{} 字节", bytes.len()));
    }
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 || bytes[bytes.len() - 2] != 0xFF || bytes[bytes.len() - 1] != 0xD9 {
        return Err("画面不是完整的 JPEG 数据".to_string());
    }

    Ok(LiveFrameCapture {
        image_base64: image_base64.to_string(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_jpeg() -> String {
        // 1×1 白 JPEG（完整 SOI/EOI），只用于校验逻辑
        base64::engine::general_purpose::STANDARD.encode([
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00,
            0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02,
            0x02, 0x02, 0x02, 0x03, 0x02, 0x02, 0x02, 0x03, 0x03, 0x03, 0x03, 0x04, 0x06, 0x04,
            0x04, 0x04, 0x04, 0x04, 0x08, 0x06, 0x06, 0x05, 0x06, 0x09, 0x08, 0x0A, 0x0A, 0x09,
            0x08, 0x09, 0x09, 0x0A, 0x0C, 0x0F, 0x0C, 0x0A, 0x0B, 0x0E, 0x0B, 0x09, 0x09, 0x0D,
            0x11, 0x0D, 0x0E, 0x0F, 0x10, 0x10, 0x11, 0x10, 0x0A, 0x0C, 0x12, 0x13, 0x12, 0x10,
            0x13, 0x0F, 0x10, 0x10, 0xFF, 0xC9, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01,
            0x01, 0x11, 0x00, 0xFF, 0xCC, 0x00, 0x06, 0x00, 0x10, 0x10, 0x05, 0xFF, 0xDA, 0x00,
            0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x7F, 0xFF, 0xD9,
        ])
    }

    #[test]
    fn accepts_complete_jpeg() {
        let capture = validate_captured_frame(&tiny_jpeg(), 1, 1).expect("valid jpeg");
        assert_eq!((capture.width, capture.height), (1, 1));
    }

    #[test]
    fn rejects_truncated_or_missing_data() {
        assert!(validate_captured_frame("", 1, 1).is_err());
        assert!(validate_captured_frame("not-base64", 1, 1).is_err());
        assert!(validate_captured_frame(
            &base64::engine::general_purpose::STANDARD.encode([0xFF, 0xD8]),
            1,
            1
        )
        .is_err());
        assert!(validate_captured_frame(&tiny_jpeg(), 0, 1).is_err());
    }
}
