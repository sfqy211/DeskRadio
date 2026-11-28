use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex as StdMutex;
use tokio::sync::{Mutex as TokioMutex, OnceCell};
use tokio::sync::mpsc;
use tokio::net::TcpListener;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use http_body_util::{BodyExt, Full, StreamBody, combinators::BoxBody};
use hyper::body::{Bytes, Frame, Incoming};
use futures_util::StreamExt;

use crate::stt::pipeline::PipelineMessage;

/// 运行时的流代理状态（端口 + 共享 URL + STT 发送器）
pub struct StreamProxyState {
    stream_url: Arc<TokioMutex<Option<String>>>,
    /// 听视频模式的音频流 URL（与直播流独立槽位，互不抢占）
    vod_url: Arc<TokioMutex<Option<String>>>,
    /// AI 抓帧用的直播视频流 URL（与 /live-audio 的纯音频流独立，
    /// 只在一次抓帧请求期间存在，避免长期占用带宽）
    live_video_url: Arc<TokioMutex<Option<String>>>,
    port: u16,
    /// #15: `stt_sender` is `Arc<Mutex<Option<...>>>` — the outer Arc is shared
    /// between StreamProxyServer and StreamProxyState (cloned into each hyper
    /// connection), while the inner Mutex protects the Option that is swapped
    /// when STT starts/stops. This double-indirection is necessary because:
    /// 1. The Arc allows cheap cloning for each HTTP connection handler.
    /// 2. The Mutex allows the sender to be swapped atomically from any task.
    /// 3. The Option allows clearing the sender when STT stops.
    stt_sender: Arc<StdMutex<Option<mpsc::Sender<PipelineMessage>>>>,
}

/// 惰性启动的本地 HTTP 流代理服务器
///
/// 在首次 IPC 调用时才绑定端口和启动 hyper 服务，
/// 避免在 `manage()` 阶段执行异步初始化。
#[derive(Clone)]
pub struct StreamProxyServer {
    state: OnceCell<Arc<StreamProxyState>>,
    proxy_client: reqwest::Client,
    stt_sender: Arc<StdMutex<Option<mpsc::Sender<PipelineMessage>>>>,
    active_stt_stream: Arc<AtomicU64>,
    /// /live-audio 活跃客户端数（音频播放器连接数）：STT 只在这个数 > 0 时才有数据流
    audio_clients: Arc<AtomicUsize>,
}

impl StreamProxyServer {
    pub fn new(proxy_client: reqwest::Client) -> Self {
        Self {
            state: OnceCell::new(),
            proxy_client,
            stt_sender: Arc::new(StdMutex::new(None)),
            active_stt_stream: Arc::new(AtomicU64::new(0)),
            audio_clients: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// 当前 /live-audio 活跃连接数（>0 表示音频正在播放）
    pub fn audio_client_count(&self) -> usize {
        self.audio_clients.load(Ordering::Relaxed)
    }

    /// 绑定 127.0.0.1:0、启动 hyper 服务，返回 StreamProxyState（包装在 Arc 中）
    async fn start_inner(
        proxy_client: reqwest::Client,
        stt_sender: Arc<StdMutex<Option<mpsc::Sender<PipelineMessage>>>>,
        active_stt_stream: Arc<AtomicU64>,
        audio_clients: Arc<AtomicUsize>,
    ) -> Result<Arc<StreamProxyState>, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("流代理服务器绑定失败: {e}"))?;

        let port = listener
            .local_addr()
            .map_err(|e| format!("获取流代理端口失败: {e}"))?
            .port();

        let stream_url: Arc<TokioMutex<Option<String>>> = Arc::new(TokioMutex::new(None));
        let vod_url: Arc<TokioMutex<Option<String>>> = Arc::new(TokioMutex::new(None));
        let live_video_url: Arc<TokioMutex<Option<String>>> = Arc::new(TokioMutex::new(None));
        let stream_url_clone = stream_url.clone();
        let vod_url_clone = vod_url.clone();
        let live_video_url_clone = live_video_url.clone();
        let proxy_client_clone = proxy_client.clone();
        let stt_sender_clone = stt_sender.clone();
        let active_stt_stream_clone = active_stt_stream.clone();

        tokio::spawn(async move {
            loop {
                let (tcp_stream, _) = match listener.accept().await {
                    Ok(s) => s,
                    Err(e) => {
                        log::error!("流代理 accept 错误: {e}");
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                        continue;
                    }
                };

                let io = TokioIo::new(tcp_stream);
                let stream_url = stream_url_clone.clone();
                let vod_url = vod_url_clone.clone();
                let live_video_url = live_video_url_clone.clone();
                let proxy_client = proxy_client_clone.clone();
                let stt_sender = stt_sender_clone.clone();
                let active_stt_stream = active_stt_stream_clone.clone();
                let audio_clients = audio_clients.clone();

                tokio::spawn(async move {
                    let service = service_fn(move |req: Request<Incoming>| {
                        let stream_url = stream_url.clone();
                        let vod_url = vod_url.clone();
                        let live_video_url = live_video_url.clone();
                        let proxy_client = proxy_client.clone();
                        let stt_sender = stt_sender.clone();
                        let active_stt_stream = active_stt_stream.clone();
                        let audio_clients = audio_clients.clone();
                        async move {
                            handle_proxy_request(req, stream_url, vod_url, live_video_url, proxy_client, stt_sender, active_stt_stream, audio_clients).await
                        }
                    });

                    if let Err(err) = http1::Builder::new()
                        .serve_connection(io, service)
                        .await
                    {
                        log::trace!("流代理连接结束: {err}");
                    }
                });
            }
        });

        let state = StreamProxyState {
            stream_url,
            vod_url,
            live_video_url,
            port,
            stt_sender,
        };

        Ok(Arc::new(state))
    }

    /// 确保服务器已启动（惰性初始化）
    async fn ensure_started(&self) -> Result<Arc<StreamProxyState>, String> {
        let stt_sender = self.stt_sender.clone();
        let active_stt_stream = self.active_stt_stream.clone();
        let audio_clients = self.audio_clients.clone();
        let proxy_client = self.proxy_client.clone();
        self.state
            .get_or_try_init(|| Self::start_inner(proxy_client, stt_sender, active_stt_stream, audio_clients))
            .await
            .map(Arc::clone)
    }

    /// 设置当前要代理的 CDN 流 URL
    pub async fn set_stream_url(&self, url: String) -> Result<(), String> {
        let state = self.ensure_started().await?;
        *state.stream_url.lock().await = Some(url);
        Ok(())
    }

    /// 清除当前流 URL
    pub async fn clear_stream_url(&self) -> Result<(), String> {
        if let Some(state) = self.state.get() {
            *state.stream_url.lock().await = None;
        }
        self.active_stt_stream.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// 设置听视频模式的音频流 CDN URL
    pub async fn set_vod_stream_url(&self, url: String) -> Result<(), String> {
        let state = self.ensure_started().await?;
        *state.vod_url.lock().await = Some(url);
        Ok(())
    }

    /// 清除听视频模式的音频流
    pub async fn clear_vod_stream_url(&self) -> Result<(), String> {
        if let Some(state) = self.state.get() {
            *state.vod_url.lock().await = None;
        }
        Ok(())
    }

    /// 设置 AI 抓帧用的直播视频流 URL
    pub async fn set_live_video_url(&self, url: String) -> Result<(), String> {
        let state = self.ensure_started().await?;
        *state.live_video_url.lock().await = Some(url);
        Ok(())
    }

    /// 清除 AI 抓帧用的直播视频流 URL
    pub async fn clear_live_video_url(&self) -> Result<(), String> {
        if let Some(state) = self.state.get() {
            *state.live_video_url.lock().await = None;
        }
        Ok(())
    }

    /// 获取 AI 抓帧的本地代理 URL
    pub async fn live_video_proxy_url(&self) -> Result<String, String> {
        let state = self.ensure_started().await?;
        Ok(format!("http://127.0.0.1:{}/live-video", state.port))
    }

    /// 设置 STT 字节发送器（从 SttManager 注入）
    pub async fn set_stt_sender(&self, sender: Option<mpsc::Sender<PipelineMessage>>) -> Result<(), String> {
        let state = self.ensure_started().await?;
        *state.stt_sender.lock().map_err(|e| format!("STT 发送器锁失败: {e}"))? = sender;
        Ok(())
    }

    /// 获取本地代理 URL
    pub async fn proxy_url(&self) -> Result<String, String> {
        let state = self.ensure_started().await?;
        Ok(format!("http://127.0.0.1:{}/live-audio", state.port))
    }

    /// 获取听视频模式的本地代理 URL（支持 Range/206，可直接作为 audio src）
    pub async fn vod_proxy_url(&self) -> Result<String, String> {
        let state = self.ensure_started().await?;
        Ok(format!("http://127.0.0.1:{}/vod-audio", state.port))
    }
}

// ── HTTP 请求处理 ──────────────────────────────────────────

fn full_body(data: impl Into<Bytes>) -> BoxBody<Bytes, std::io::Error> {
    Full::new(data.into())
        .map_err(|e| -> std::io::Error { match e {} })
        .boxed()
}

async fn handle_proxy_request(
    req: Request<Incoming>,
    stream_url: Arc<TokioMutex<Option<String>>>,
    vod_url: Arc<TokioMutex<Option<String>>>,
    live_video_url: Arc<TokioMutex<Option<String>>>,
    proxy_client: reqwest::Client,
    stt_sender: Arc<StdMutex<Option<mpsc::Sender<PipelineMessage>>>>,
    active_stt_stream: Arc<AtomicU64>,
    audio_clients: Arc<AtomicUsize>,
) -> Result<Response<BoxBody<Bytes, std::io::Error>>, std::io::Error> {
    // CORS preflight
    if req.method() == Method::OPTIONS {
        return Ok(Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header("Access-Control-Allow-Origin", "*")
            .header("Access-Control-Allow-Methods", "GET, OPTIONS")
            .header("Access-Control-Allow-Headers", "Range")
            .header("Access-Control-Max-Age", "86400")
            .body(full_body(Bytes::new()))
            .unwrap());
    }

    match req.uri().path() {
        "/live-audio" => {
            handle_live_audio(req, stream_url, proxy_client, stt_sender, active_stt_stream, audio_clients).await
        }
        // 听视频模式：DASH 音轨代理，Range/206 直通以支持进度条拖动
        "/vod-audio" => handle_vod_audio(req, vod_url, proxy_client).await,
        // AI 抓帧：直播视频流的一次性代理（前端隐藏 video 解码后立即断开）
        "/live-video" => handle_live_video(req, live_video_url, proxy_client).await,
        _ => Ok(Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header("Access-Control-Allow-Origin", "*")
            .body(full_body("Not Found"))
            .unwrap()),
    }
}

async fn handle_vod_audio(
    req: Request<Incoming>,
    vod_url: Arc<TokioMutex<Option<String>>>,
    proxy_client: reqwest::Client,
) -> Result<Response<BoxBody<Bytes, std::io::Error>>, std::io::Error> {
    if req.method() != Method::GET {
        return Ok(Response::builder()
            .status(StatusCode::METHOD_NOT_ALLOWED)
            .header("Access-Control-Allow-Origin", "*")
            .body(full_body("Method Not Allowed"))
            .unwrap());
    }

    let url = vod_url.lock().await.clone();
    let url = match url {
        Some(u) => u,
        None => {
            return Ok(Response::builder()
                .status(StatusCode::SERVICE_UNAVAILABLE)
                .header("Access-Control-Allow-Origin", "*")
                .body(full_body("No audio stream configured"))
                .unwrap());
        }
    };

    let mut upstream = proxy_client
        .get(&url)
        .header("Referer", crate::bili::BILI_REFERER);
    // 透传浏览器的 Range 请求（audio 元素 seek 时发起），CDN 返回 206 分段
    if let Some(range) = req.headers().get("range") {
        if let Ok(v) = range.to_str() {
            upstream = upstream.header("Range", v);
        }
    }

    let response = match upstream.send().await {
        Ok(r) => r,
        Err(e) => {
            return Ok(Response::builder()
                .status(StatusCode::BAD_GATEWAY)
                .header("Access-Control-Allow-Origin", "*")
                .body(full_body(format!("CDN request failed: {e}")))
                .unwrap());
        }
    };

    if !response.status().is_success() {
        return Ok(Response::builder()
            .status(StatusCode::BAD_GATEWAY)
            .header("Access-Control-Allow-Origin", "*")
            .body(full_body(format!("CDN returned: {}", response.status())))
            .unwrap());
    }

    let mut builder = Response::builder()
        .status(response.status())
        .header("Access-Control-Allow-Origin", "*")
        .header("Accept-Ranges", "bytes");
    for name in ["content-type", "content-length", "content-range"] {
        if let Some(value) = response.headers().get(name) {
            builder = builder.header(name, value);
        }
    }

    let stream = response.bytes_stream().map(|result: Result<Bytes, reqwest::Error>| {
        match result {
            Ok(bytes) => Ok(Frame::data(bytes)),
            Err(e) => Err(std::io::Error::new(std::io::ErrorKind::Other, e)),
        }
    });

    Ok(builder.body(BodyExt::boxed(StreamBody::new(stream))).unwrap())
}

/// AI 抓帧专用：代理完整直播流（视频 + 音频）。
///
/// 与 `/live-audio` 分开是故意的：黑听模式仍然只拉纯音频，抓帧只在
/// AI 明确要画面时临时拉一路视频，拿到帧后前端立即断开。
async fn handle_live_video(
    req: Request<Incoming>,
    live_video_url: Arc<TokioMutex<Option<String>>>,
    proxy_client: reqwest::Client,
) -> Result<Response<BoxBody<Bytes, std::io::Error>>, std::io::Error> {
    if req.method() != Method::GET {
        return Ok(Response::builder()
            .status(StatusCode::METHOD_NOT_ALLOWED)
            .header("Access-Control-Allow-Origin", "*")
            .body(full_body("Method Not Allowed"))
            .unwrap());
    }

    let url = live_video_url.lock().await.clone();
    let url = match url {
        Some(u) => u,
        None => {
            return Ok(Response::builder()
                .status(StatusCode::SERVICE_UNAVAILABLE)
                .header("Access-Control-Allow-Origin", "*")
                .body(full_body("No live video stream configured"))
                .unwrap());
        }
    };

    let response = match proxy_client
        .get(&url)
        .header("Referer", crate::bili::BILI_REFERER)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return Ok(Response::builder()
                .status(StatusCode::BAD_GATEWAY)
                .header("Access-Control-Allow-Origin", "*")
                .body(full_body(format!("CDN request failed: {e}")))
                .unwrap());
        }
    };

    if !response.status().is_success() {
        return Ok(Response::builder()
            .status(StatusCode::BAD_GATEWAY)
            .header("Access-Control-Allow-Origin", "*")
            .body(full_body(format!("CDN returned: {}", response.status())))
            .unwrap());
    }

    let stream = response.bytes_stream().map(|result: Result<Bytes, reqwest::Error>| {
        match result {
            Ok(bytes) => Ok(Frame::data(bytes)),
            Err(e) => Err(std::io::Error::new(std::io::ErrorKind::Other, e)),
        }
    });

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "video/x-flv")
        .header("Cache-Control", "no-cache")
        .header("Access-Control-Allow-Origin", "*")
        .body(BodyExt::boxed(StreamBody::new(stream)))
        .unwrap())
}

async fn handle_live_audio(
    req: Request<Incoming>,
    stream_url: Arc<TokioMutex<Option<String>>>,
    proxy_client: reqwest::Client,
    stt_sender: Arc<StdMutex<Option<mpsc::Sender<PipelineMessage>>>>,
    active_stt_stream: Arc<AtomicU64>,
    audio_clients: Arc<AtomicUsize>,
) -> Result<Response<BoxBody<Bytes, std::io::Error>>, std::io::Error> {
    if req.method() != Method::GET {
        return Ok(Response::builder()
            .status(StatusCode::METHOD_NOT_ALLOWED)
            .header("Access-Control-Allow-Origin", "*")
            .body(full_body("Method Not Allowed"))
            .unwrap());
    }

    let url = stream_url.lock().await.clone();
    let url = match url {
        Some(u) => u,
        None => {
            return Ok(Response::builder()
                .status(StatusCode::SERVICE_UNAVAILABLE)
                .header("Access-Control-Allow-Origin", "*")
                .body(full_body("No stream URL configured"))
                .unwrap());
        }
    };

    let response = match proxy_client
        .get(&url)
        .header("Referer", crate::bili::BILI_REFERER)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return Ok(Response::builder()
                .status(StatusCode::BAD_GATEWAY)
                .header("Access-Control-Allow-Origin", "*")
                .body(full_body(format!("CDN request failed: {e}")))
                .unwrap());
        }
    };

    if !response.status().is_success() {
        return Ok(Response::builder()
            .status(StatusCode::BAD_GATEWAY)
            .header("Access-Control-Allow-Origin", "*")
            .body(full_body(format!("CDN returned: {}", response.status())))
            .unwrap());
    }

    let stt_stream_id = active_stt_stream.fetch_add(1, Ordering::Relaxed) + 1;

    // 活跃音频客户端计数：STT 与 MCP 状态都靠它判断「音频是否在播」。
    // 守卫被 move 进流式 body 的闭包，连接断开（body 被 drop）时递减。
    audio_clients.fetch_add(1, Ordering::Relaxed);
    let client_guard = AudioClientGuard {
        counter: audio_clients.clone(),
    };

    // 通知 STT 管线重置音频时间轴：新连接是 CDN 重新拉起的完整流，
    // 播放器 currentTime 也随新 MSE 实例归零，两侧需要同时回到新起点。
    // （旧连接已入队的残余字节会在该消息之前被处理，顺序天然正确。）
    if let Ok(guard) = stt_sender.lock() {
        if let Some(sender) = guard.as_ref() {
            let _ = sender.try_send(PipelineMessage::ResetStream);
        }
    }

    // 将 reqwest 字节流 → hyper Body 流，同时 tee 到 STT 管道。
    // mpegts.js 在启动/重连时可能短暂存在多个 /live-audio 连接；
    // STT 只接收最新连接，避免同一段音频被并发旧连接重复送入识别器。
    let stream = response.bytes_stream().map(move |result: Result<Bytes, reqwest::Error>| {
        let _alive = &client_guard;
        match result {
            Ok(bytes) => {
                // Tee to STT pipeline (Bytes::clone is reference-counted, zero-copy)
                if active_stt_stream.load(Ordering::Relaxed) == stt_stream_id {
                    if let Ok(guard) = stt_sender.lock() {
                        if let Some(sender) = guard.as_ref() {
                            let _ = sender.try_send(PipelineMessage::Bytes(bytes.clone()));
                        }
                    }
                }
                Ok(Frame::data(bytes))
            }
            Err(e) => Err(std::io::Error::new(std::io::ErrorKind::Other, e)),
        }
    });

    let body = BodyExt::boxed(StreamBody::new(stream));

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "audio/x-flv")
        .header("Cache-Control", "no-cache")
        .header("Access-Control-Allow-Origin", "*")
        .body(body)
        .unwrap())
}

/// /live-audio 活跃客户端计数守卫：随流式 body 一起被 drop，连接断开时计数回落
struct AudioClientGuard {
    counter: Arc<AtomicUsize>,
}

impl Drop for AudioClientGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::Relaxed);
    }
}
