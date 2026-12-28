//! Zero-copy audio tee fan-out hub and standalone 2-second singing monitor.
//!
//! `StreamProxyServer` only exposes a single `PipelineMessage` sender slot.
//! This hub sits in that slot, fans out each chunk (via cheap refcount clone)
//! to both an optional STT pipeline and a dedicated blocking singing monitor
//! that keeps tracking singing state even when STT captions are turned off.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use danmaku_kit::stream_proxy::{PipelineMessage, StreamProxyServer};
use sherpa_onnx::LinearResampler;
use tokio::sync::mpsc;

use super::flv_demux::FlvDemuxer;
use super::pipeline::AacDecoder;
use super::singing::{SingingDetector, SingingTracker};

const TARGET_SAMPLE_RATE: u64 = 16_000;
const WINDOW_SAMPLES: usize = 32_000; // 2 seconds at 16kHz
const INITIAL_SAMPLE_RATE: u32 = 48_000;
const CHANNEL_CAPACITY: usize = 128;

/// Owns the proxy tee fan-out and allows STT pipelines to attach/detach
/// without disturbing the standalone singing monitor.
pub struct AudioTeeHub {
    stt_tx: Arc<Mutex<Option<mpsc::Sender<PipelineMessage>>>>,
}

impl AudioTeeHub {
    /// Register a fan-out tee on `stream_proxy` and start the standalone
    /// 2-second singing monitor on a blocking worker thread.
    pub async fn start(
        stream_proxy: Arc<StreamProxyServer>,
        detector_dir: PathBuf,
        singing_state: Arc<Mutex<SingingTracker>>,
        room_id_fn: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
    ) -> Self {
        let stt_tx: Arc<Mutex<Option<mpsc::Sender<PipelineMessage>>>> =
            Arc::new(Mutex::new(None));

        let (hub_tx, mut hub_rx) = mpsc::channel::<PipelineMessage>(CHANNEL_CAPACITY);
        if let Err(e) = stream_proxy.set_stt_sender(Some(hub_tx)).await {
            log::warn!("AudioTeeHub: failed to register tee sender on stream proxy: {e}");
        }

        let (singing_tx, singing_rx) = mpsc::channel::<PipelineMessage>(CHANNEL_CAPACITY);

        let stt_tx_fanout = stt_tx.clone();
        tokio::spawn(async move {
            log::info!("AudioTeeHub fan-out task started");
            while let Some(msg) = hub_rx.recv().await {
                match msg {
                    PipelineMessage::Bytes(bytes) => {
                        if !singing_tx.is_closed() {
                            let _ = singing_tx.try_send(PipelineMessage::Bytes(bytes.clone()));
                        }
                        let sender = stt_tx_fanout
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        if let Some(tx) = sender {
                            let _ = tx.try_send(PipelineMessage::Bytes(bytes));
                        }
                    }
                    PipelineMessage::ResetStream => {
                        if !singing_tx.is_closed() {
                            let _ = singing_tx.try_send(PipelineMessage::ResetStream);
                        }
                        let sender = stt_tx_fanout
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        if let Some(tx) = sender {
                            let _ = tx.try_send(PipelineMessage::ResetStream);
                        }
                    }
                }
            }
            log::info!("AudioTeeHub fan-out task stopped");
        });

        tokio::task::spawn_blocking(move || {
            run_singing_monitor(detector_dir, singing_rx, singing_state, room_id_fn);
        });

        Self { stt_tx }
    }

    /// Attach an STT pipeline bytes sender to receive fanned-out audio.
    pub fn attach_stt(&self, tx: mpsc::Sender<PipelineMessage>) {
        let mut slot = self.stt_tx.lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(tx);
    }

    /// Detach the current STT pipeline without stopping the singing monitor.
    pub fn detach_stt(&self) {
        let mut slot = self.stt_tx.lock().unwrap_or_else(|e| e.into_inner());
        *slot = None;
    }
}

fn drain_windows(
    window: &mut Vec<f32>,
    audio_samples: &mut u64,
    detector: &mut SingingDetector,
    singing_state: &Mutex<SingingTracker>,
    room_id_fn: &(dyn Fn() -> Option<u64> + Send + Sync),
) {
    while window.len() >= WINDOW_SAMPLES {
        let chunk: Vec<f32> = window.drain(..WINDOW_SAMPLES).collect();
        *audio_samples += WINDOW_SAMPLES as u64;
        let audio_ts_ms = (*audio_samples * 1000 / TARGET_SAMPLE_RATE) as i64;
        let analysis = detector.analyze(&chunk);
        let room_id = room_id_fn();
        let now_secs = crate::ai::context::now_secs();
        if let Ok(mut state) = singing_state.lock() {
            state.ingest_window(room_id, analysis, audio_ts_ms, now_secs);
        }
    }
}

fn run_singing_monitor(
    detector_dir: PathBuf,
    mut singing_rx: mpsc::Receiver<PipelineMessage>,
    singing_state: Arc<Mutex<SingingTracker>>,
    room_id_fn: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
) {
    // Construct sherpa-onnx handles on the blocking thread so !Send values never cross threads.
    let Some(mut detector) = SingingDetector::load(&detector_dir) else {
        if let Ok(mut state) = singing_state.lock() {
            state.set_available(false);
        }
        log::warn!(
            "singing monitor: CED detector unavailable at {}",
            detector_dir.display()
        );
        return;
    };

    let mut flv_demuxer = FlvDemuxer::new();
    let mut last_sample_rate: u32 = INITIAL_SAMPLE_RATE;
    let Some(mut resampler) =
        LinearResampler::create(last_sample_rate as i32, TARGET_SAMPLE_RATE as i32)
    else {
        if let Ok(mut state) = singing_state.lock() {
            state.set_available(false);
        }
        log::error!("singing monitor: failed to create resampler for {last_sample_rate}Hz");
        return;
    };

    if let Ok(mut state) = singing_state.lock() {
        state.set_available(true);
    }

    let mut aac_decoder: Option<AacDecoder> = None;
    let mut f32_buffer: Vec<f32> = Vec::new();
    let mut window: Vec<f32> = Vec::with_capacity(WINDOW_SAMPLES);
    let mut audio_samples: u64 = 0;

    log::info!("singing monitor: started (2s window @ {}Hz)", TARGET_SAMPLE_RATE);

    loop {
        let bytes = match singing_rx.blocking_recv() {
            None => break,
            Some(PipelineMessage::ResetStream) => {
                flv_demuxer = FlvDemuxer::new();
                aac_decoder = None;
                last_sample_rate = INITIAL_SAMPLE_RATE;
                if let Some(new_resampler) =
                    LinearResampler::create(last_sample_rate as i32, TARGET_SAMPLE_RATE as i32)
                {
                    resampler = new_resampler;
                } else {
                    log::error!(
                        "singing monitor: failed to recreate resampler on reset for {last_sample_rate}Hz"
                    );
                }
                f32_buffer.clear();
                window.clear();
                audio_samples = 0;
                detector.reset();
                if let Ok(mut state) = singing_state.lock() {
                    state.reset_stream();
                }
                continue;
            }
            Some(PipelineMessage::Bytes(b)) => b,
        };

        let aac_frames = flv_demuxer.feed_bytes(bytes.as_ref());

        let current_sample_rate = flv_demuxer.sample_rate();
        if current_sample_rate != last_sample_rate {
            log::info!(
                "singing monitor: sample rate changed from {last_sample_rate} to {current_sample_rate}, recreating resampler"
            );
            let leftover = resampler.resample(&[], true);
            if !leftover.is_empty() {
                window.extend_from_slice(&leftover);
                drain_windows(
                    &mut window,
                    &mut audio_samples,
                    &mut detector,
                    &singing_state,
                    room_id_fn.as_ref(),
                );
            }
            if let Some(new_resampler) =
                LinearResampler::create(current_sample_rate as i32, TARGET_SAMPLE_RATE as i32)
            {
                resampler = new_resampler;
                last_sample_rate = current_sample_rate;
            } else {
                log::error!(
                    "singing monitor: failed to create resampler for {current_sample_rate}Hz"
                );
            }
        }

        let chunk_size = (last_sample_rate as usize * 20 / 1000).max(1);

        for frame in aac_frames {
            if aac_decoder.is_none() {
                let sr = flv_demuxer.sample_rate();
                let ch = flv_demuxer.channels();
                match AacDecoder::new(sr, ch) {
                    Ok(decoder) => {
                        log::info!("singing monitor: AAC decoder initialized ({sr}Hz, {ch}ch)");
                        aac_decoder = Some(decoder);
                    }
                    Err(e) => {
                        log::warn!("singing monitor: failed to init AAC decoder: {e}");
                        continue;
                    }
                }
            }

            let f32_samples = match aac_decoder.as_mut() {
                Some(decoder) => decoder.decode_frame(&frame),
                None => continue,
            };

            match f32_samples {
                Ok(samples) => {
                    if samples.is_empty() {
                        continue;
                    }
                    f32_buffer.extend_from_slice(&samples);

                    while f32_buffer.len() >= chunk_size {
                        let resampled = resampler.resample(&f32_buffer[..chunk_size], false);
                        f32_buffer.drain(..chunk_size);
                        if !resampled.is_empty() {
                            window.extend_from_slice(&resampled);
                            drain_windows(
                                &mut window,
                                &mut audio_samples,
                                &mut detector,
                                &singing_state,
                                room_id_fn.as_ref(),
                            );
                        }
                    }
                }
                Err(e) => {
                    log::trace!("singing monitor: AAC decode error: {e}");
                    let sr = flv_demuxer.sample_rate();
                    let ch = flv_demuxer.channels();
                    match AacDecoder::new(sr, ch) {
                        Ok(decoder) => {
                            aac_decoder = Some(decoder);
                            log::trace!("singing monitor: AAC decoder reset after error");
                        }
                        Err(e) => {
                            aac_decoder = None;
                            log::warn!("singing monitor: failed to reset AAC decoder: {e}");
                        }
                    }
                    continue;
                }
            }

            if aac_decoder.as_ref().is_some_and(AacDecoder::should_recreate) {
                let sr = flv_demuxer.sample_rate();
                let ch = flv_demuxer.channels();
                match AacDecoder::new(sr, ch) {
                    Ok(decoder) => {
                        aac_decoder = Some(decoder);
                        log::trace!(
                            "singing monitor: AAC decoder reset after consecutive decode errors"
                        );
                    }
                    Err(e) => {
                        aac_decoder = None;
                        log::warn!("singing monitor: failed to reset AAC decoder: {e}");
                    }
                }
            }
        }
    }

    log::info!("singing monitor: stopped");
}
