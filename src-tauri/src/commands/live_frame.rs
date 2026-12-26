//! 弹幕小窗按需抓取一帧，只有用户点击复制时才解码并写入系统剪贴板。

use crate::AppState;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageFormat, ImageReader, Limits};
use std::io::Cursor;
use tauri::{image::Image, AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSnapshot {
    room_id: u64,
    source: &'static str,
    captured_at: Option<i64>,
    image_base64: String,
}

#[tauri::command]
pub async fn capture_live_snapshot(
    app: AppHandle,
    state: State<'_, AppState>,
    room_id: u64,
) -> Result<LiveSnapshot, String> {
    if room_id == crate::bili::mock::MOCK_ROOM_ID {
        return Err("SNAPSHOT_UNAVAILABLE".into());
    }
    let frame = crate::ai::tools::live::capture_current_frame(
        &app,
        state.inner(),
        Some(room_id),
        1920,
        true,
    )
    .await
    .map_err(|error| error.message)?;
    Ok(LiveSnapshot {
        room_id: frame.room_id,
        source: frame.source,
        captured_at: frame.captured_at,
        image_base64: frame.image_base64,
    })
}

fn decode_snapshot(encoded: &str) -> Result<Image<'static>, String> {
    // 关键帧最大 8 MiB，解码前同时限制压缩数据和像素尺寸。
    const MAX_BYTES: usize = 8 * 1024 * 1024;
    if encoded.len() > MAX_BYTES.div_ceil(3) * 4 {
        return Err("快照过大".into());
    }
    let bytes = STANDARD.decode(encoded).map_err(|e| e.to_string())?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg);
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    reader.limits(limits);
    let rgba = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(Image::new_owned(rgba.into_raw(), width, height))
}

/// 使用预览中的 JPEG，避免复制时重新抓帧。后台小窗也可直接写入图片。
#[tauri::command]
pub async fn copy_live_snapshot(app: AppHandle, image_base64: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let image = decode_snapshot(&image_base64)?;
        app.clipboard()
            .write_image(&image)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_image_preserves_jpeg_dimensions_and_rejects_invalid_data() {
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode(
                &[255, 0, 0, 255, 0, 0],
                2,
                1,
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        let image = decode_snapshot(&STANDARD.encode(jpeg)).unwrap();
        assert_eq!((image.width(), image.height()), (2, 1));
        assert_eq!(image.rgba().len(), 8);
        assert!(image.rgba()[0] > 240);
        assert_eq!(image.rgba()[3], 255);
        assert!(decode_snapshot("not-base64").is_err());
        assert!(decode_snapshot(&STANDARD.encode(b"broken jpeg")).is_err());
    }
}
