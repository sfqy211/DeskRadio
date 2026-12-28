//! 直播音频只经过一个本地识别器。定稿后将同一条字幕分发到弹幕窗、AI 上下文和 MCP。

pub mod audio_hub;
pub mod flv_demux;
pub mod pipeline;
mod singing;
pub mod video_stt;
pub(crate) mod x_asr;

pub use audio_hub::AudioTeeHub;
pub use singing::{AudioActivityState, SingingSnapshot, SingingTracker};

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, Notify};

use crate::proxy::stream_proxy::StreamProxyServer;

/// 直播定稿字幕。is_final 保留 IPC 兼容性，输出始终为 true。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SttTranscript {
    /// 所属直播间，供跨房间存活的 MCP 会话过滤。
    #[serde(skip)]
    pub room_id: Option<u64>,
    pub text: String,
    pub is_final: bool,
    /// Audio-stream timestamp (ms since the current tee connection started),
    /// so the frontend can align captions with the player's currentTime
    /// instead of wall-clock arrival time.
    pub audio_ts_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<i64>,
    #[serde(default)]
    pub from_stream_start: bool,
    /// Timeline generation: incremented on every tee stream switch/reset.
    /// A change of value tells the frontend to re-anchor its alignment.
    pub epoch: u64,
}

/// Manages the STT pipeline lifecycle.
pub struct SttManager {
    pipeline: Option<pipeline::SttPipeline>,
    transcript_handle: Option<tokio::task::JoinHandle<()>>,
    /// Notify channel for instant cancellation of the transcript emit loop (#8)
    cancel_notify: Arc<Notify>,
    stream_proxy: Arc<StreamProxyServer>,
    audio_hub: Option<Arc<tokio::sync::Mutex<Option<AudioTeeHub>>>>,
}

impl SttManager {
    /// Start the STT pipeline with the given model directory.
    pub async fn start(
        model_dir: String,
        custom_hotwords: Vec<String>,
        app_handle: AppHandle,
        stream_proxy: Arc<StreamProxyServer>,
    ) -> Result<Self, String> {
        // Create channel for transcripts (pipeline → emit loop)
        let (transcript_tx, mut transcript_rx) = mpsc::channel::<SttTranscript>(128);

        // 音频可能先于弹幕连接启动，优先使用开窗或切房时保存的房间号。
        let state = app_handle.state::<crate::AppState>();
        let room_id = crate::selections_store::load_values(&state, &["currentRoomId".into()])
            .ok()
            .and_then(|values| values.get("currentRoomId")?.as_u64())
            .or_else(|| state.live_context.lock().ok()?.room_id);
        let anchor = room_id
            .filter(|_| x_asr::is_model_dir(std::path::Path::new(&model_dir)))
            .and_then(|id| crate::room_store::get_room_display_info(&state, id))
            .map(|(name, _)| name)
            .unwrap_or_default();
        let resources = app_handle.path().resource_dir().map_err(|e| e.to_string())?;
        let pipeline = pipeline::SttPipeline::start(
            &model_dir,
            x_asr::LiveHotwords { anchor, custom: custom_hotwords },
            resources.join("resources/ced"),
            state.singing_state.clone(),
            room_id,
            transcript_tx,
        )?;

        // Get the bytes sender for the proxy to tee into
        let bytes_sender = pipeline.get_bytes_sender();

        // Attach to the shared audio tee hub when available so stopping STT
        // never disconnects the standalone singing monitor.
        let hub_slot = state.audio_hub.clone();
        let fallback_sender = {
            let hub_guard = hub_slot.lock().await;
            if let Some(hub) = hub_guard.as_ref() {
                hub.attach_stt(bytes_sender);
                None
            } else {
                Some(bytes_sender)
            }
        };
        let audio_hub = if let Some(bytes_sender) = fallback_sender {
            stream_proxy
                .set_stt_sender(Some(bytes_sender))
                .await
                .map_err(|e| format!("注入 STT 发送器失败: {e}"))?;
            None
        } else {
            Some(hub_slot)
        };

        // Spawn a tokio task to emit transcript events to the frontend.
        // Uses Notify for instant cancellation instead of 100ms polling (#8).
        let cancel_notify = Arc::new(Notify::new());
        let cancel_wait = cancel_notify.clone();

        let transcript_handle = tokio::spawn(async move {
            log::info!("STT transcript emit loop started");
            loop {
                tokio::select! {
                    biased;
                    _ = cancel_wait.notified() => {
                        log::info!("STT transcript emit loop cancelled");
                        break;
                    }
                    msg = transcript_rx.recv() => {
                        let Some(mut transcript) = msg else { break };
                        transcript.room_id = room_id;
                        let state = app_handle.state::<crate::AppState>();
                        // 切房时旧管线可能还在排空，拒绝把上一房间的字幕发给新房间。
                        {
                            let mut context = state.live_context.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(active_room) = context.room_id {
                                if Some(active_room) != room_id {
                                    continue;
                                }
                                context.push_transcript(
                                    &transcript.text,
                                    transcript.audio_ts_ms,
                                    transcript.epoch,
                                );
                                // 与 watch 的回填和订阅共用上下文锁，避免同一句重复或丢失。
                                let _ = state.transcript_bus.send(transcript.clone());
                            }
                        }
                        let _ = app_handle.emit("stt-transcript", &transcript);
                    }
                }
            }
        });

        Ok(Self {
            pipeline: Some(pipeline),
            transcript_handle: Some(transcript_handle),
            cancel_notify,
            stream_proxy,
            audio_hub,
        })
    }

    /// Stop the pipeline and cleanup.
    pub async fn stop(&mut self) -> Result<(), String> {
        // Instantly notify the emit loop to stop (#8)
        self.cancel_notify.notify_one();

        // Detach from the shared hub when present so the singing monitor keeps
        // receiving audio; otherwise clear the proxy sender directly.
        if let Some(hub_slot) = self.audio_hub.as_ref() {
            let hub_guard = hub_slot.lock().await;
            if let Some(hub) = hub_guard.as_ref() {
                hub.detach_stt();
            }
        } else {
            // Clear the STT sender from the proxy
            self.stream_proxy.set_stt_sender(None).await?;
        }

        // Stop the pipeline (drops bytes_tx, unblocking the pipeline thread)
        if let Some(mut pipeline) = self.pipeline.take() {
            pipeline.stop().await;
        }

        // Wait for the transcript emit handle
        if let Some(handle) = self.transcript_handle.take() {
            handle.abort();
            let _ = handle.await;
        }

        Ok(())
    }
}
