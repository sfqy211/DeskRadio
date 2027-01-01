mod ai;
mod brand_icon;
mod bili;
mod commands;
mod credential_store;
mod db;
mod emoticon_store;
mod locale;
mod mcp;
mod message_template_store;
mod models;
mod proxy;
mod room_store;
mod selections_store;
mod send_queue;
mod settings_store;
mod stt;
mod tray;
mod window_dock;
mod window_shell;
mod window_state;
mod window_stealth;
mod shortcuts;
mod focus;
mod fullscreen_input;
mod screen_luminance;

use bili::credential::BiliCredential;
use bili::wbi::WbiKeyCache;
use bili::ws_client::DanmakuWsClient;
use bili::buvid::ensure_buvid;
use proxy::stream_proxy::StreamProxyServer;
use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};
use tauri::Manager;
use tauri::WindowEvent;
use tokio::sync::{oneshot, Mutex as TokioMutex};

const PROXY_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";

/// 产品显示名。中文名「工位电台」只用于首页、发布页和文档等介绍性文案。
pub const APP_NAME: &str = "DeskRadio";

pub struct AutoSenderState {
    pub shutdown_tx: Option<oneshot::Sender<()>>,
}

pub struct AutoLikeState {
    pub shutdown_tx: Option<oneshot::Sender<()>>,
}

pub struct AppState {
    pub credential: TokioMutex<Option<BiliCredential>>,
    pub sending_credential: TokioMutex<Option<BiliCredential>>,
    pub credentials: std::sync::Mutex<HashMap<String, BiliCredential>>,
    pub active_account_id: std::sync::Mutex<Option<String>>,
    pub account_metas: std::sync::Mutex<HashMap<String, credential_store::AccountMeta>>,
    pub wbi_cache: Arc<TokioMutex<WbiKeyCache>>,
    pub ws_client: TokioMutex<Option<DanmakuWsClient>>,
    main_window_creation: TokioMutex<()>,
    danmaku_exit_target: TokioMutex<commands::room::DanmakuExitTarget>,
    pub auto_sender: TokioMutex<AutoSenderState>,
    pub auto_like: TokioMutex<AutoLikeState>,
    pub db: Arc<StdMutex<Option<rusqlite::Connection>>>,
    pub send_queue: Arc<TokioMutex<Option<send_queue::SendQueue>>>,
    pub proxy_client: reqwest::Client,
    pub stream_proxy: Arc<StreamProxyServer>,
    live_audio: TokioMutex<commands::room::LiveAudioSlot>,
    pub stt_manager: Arc<TokioMutex<Option<stt::SttManager>>>,
    /// 独立 2s CED 声学活动状态（不依赖 STT 开关）
    pub singing_state: Arc<StdMutex<stt::SingingTracker>>,
    /// 共享音频分流中心（把 StreamProxy 音频分给 CED 检测器）
    pub audio_hub: Arc<TokioMutex<Option<stt::AudioTeeHub>>>,
    /// 正在进行的 STT 模型下载任务（None = 空闲；单并发）
    pub stt_download_job: Arc<TokioMutex<Option<commands::stt_download::DownloadJob>>>,
    /// 视频语音转字幕的会话内缓存（`bvid:cid` -> 字幕轨道；重启即清空）
    pub video_stt_cache:
        Arc<StdMutex<HashMap<String, stt::video_stt::VideoSttTrack>>>,
    /// 正在进行的视频语音识别任务（None = 空闲；单并发，切视频即取消）
    pub video_stt_job: Arc<TokioMutex<Option<stt::video_stt::VideoSttJob>>>,
    /// 各窗口的侧边吸附状态（label -> DockState）
    pub window_docks: std::sync::Mutex<HashMap<String, window_dock::DockState>>,
    /// 退出吸附后的拖动冷却集合：冷却中的窗口即使贴边也不重新吸附，
    /// 直到被拖离边缘才移出冷却（对齐 QQ：展开后拖离边缘即保持正常窗口）
    pub dock_cooldowns: std::sync::Mutex<std::collections::HashSet<String>>,
    /// 显式进入直播间后的一次性吸附布防：窗口处于贴边位置时无需先拖动也能自动收起
    /// （启动恢复 / 托盘显隐不布防，保持贴边恢复不误收起）
    pub dock_auto_arm: std::sync::Mutex<std::collections::HashSet<String>>,
    /// 弹幕窗口是否处于「仅输入框」紧凑模式（true = 高度锁定输入栏、不参与吸附）
    pub danmaku_input_only: std::sync::atomic::AtomicBool,
    /// 收起条开关的内存镜像（false = 收缩态不可见，命中区铺满原窗口跨度）。
    /// 由 update_settings 同步，供 50ms 光标轮询与几何计算读取——不能每次读库
    pub dock_enabled: std::sync::atomic::AtomicBool,
    /// 「跟随背景」的内存镜像。背景颜色高频采样（~120ms 一次），
    /// 每次读库会成为主要开销，故与设置同步到内存
    pub auto_theme_from_background: std::sync::atomic::AtomicBool,
    /// 「仅输入框」表情面板展开中（true = 窗口是临时面板几何，持久化跳过）
    pub danmaku_emote_panel: std::sync::atomic::AtomicBool,
    /// 展开面板前保存的紧凑栏几何（收起时恢复）
    pub danmaku_emote_saved: std::sync::Mutex<Option<EmotePanelSaved>>,
    /// 各弹幕小窗的隐身模式运行时状态（label -> 状态；无条目 = 未开启）。
    /// 开启后窗口内容按光标位置自动隐显，隐态下点击穿透（见 window_stealth）。
    pub danmaku_stealth: std::sync::Mutex<HashMap<String, window_stealth::StealthRuntime>>,
    /// 最近一次全局快捷键注册的失败清单（设置页展示；空 = 全部成功）
    pub shortcut_errors: std::sync::Mutex<Vec<String>>,
    /// 已保存房间的开播状态缓存（None = 尚未成功拉取，托盘退回显示全部房间）
    pub live_status: tokio::sync::watch::Sender<Option<HashMap<u64, crate::models::room::LiveStatusInfo>>>,
    /// 直播间的滚动上下文（最近弹幕/礼物/指标）。MCP server 跑在 Rust 进程内，
    /// 拿不到前端的 zustand store，所以 ws 客户端在此额外留一份
    pub live_context: std::sync::Mutex<ai::context::LiveContext>,
    /// AI 工具调用的待确认注册表：请求方在此等待用户在弹窗里的决定
    pub ai_pending_confirm: std::sync::Mutex<ai::confirm::ConfirmRegistry>,
    /// AI 抓帧等待注册表：工具层等前端隐藏 video 解码后回传 JPEG
    pub ai_frame_requests: std::sync::Mutex<ai::frame::FrameRegistry>,
    /// 抓帧串行锁：/live-video 只有一个代理槽位，多请求必须排队
    pub live_frame_lock: TokioMutex<()>,
    /// MCP server 句柄（None = 尚未启动）
    pub mcp_server: mcp::server::ServerSlot,
    /// AI 长会话（任意房间后台采集，仅 MCP 使用）
    pub live_watch: ai::watch::WatchManager,
    /// 当前房间的 STT 定稿片段广播（长会话据此写入字幕事件）
    pub transcript_bus: tokio::sync::broadcast::Sender<stt::SttTranscript>,
    /// AI 实时解读结果（按直播间，内存环形缓冲；弹幕窗 AI Tab 从这里读取）
    pub ai_insights: std::sync::Mutex<ai::insights::AiInsightStore>,
    /// 内置 AI 解读运行状态（最近运行/错误/窗口游标）
    pub ai_internal_status: std::sync::Mutex<ai::internal::InternalAiStatus>,
    /// 当前主题强调色（托盘/窗口图标着色用；新窗口创建时继承）
    pub brand_accent: std::sync::Mutex<Option<(u8, u8, u8)>>,
}

/// 「仅输入框」模式展开表情面板前保存的紧凑栏几何
#[derive(Debug, Clone, Copy)]
pub struct EmotePanelSaved {
    /// 紧凑栏位置（物理像素）
    pub pos: (i32, i32),
    /// 紧凑栏尺寸（逻辑像素，宽度恢复用；高度恒为 INPUT_ONLY_H）
    pub size: (f64, f64),
    /// 面板展开瞬间的窗口位置（物理像素），收起时回算拖动位移
    pub open_pos: (i32, i32),
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Shared reqwest::Client for both stream proxy and BiliApiClient.
    // Pool params are per-host, so API calls (api.bilibili.com) and
    // CDN streaming (live-play-url) use independent connection pools.
    let proxy_client = reqwest::Client::builder()
        .user_agent(PROXY_USER_AGENT)
        .pool_max_idle_per_host(2)
        .pool_idle_timeout(std::time::Duration::from_secs(30))
        .tcp_keepalive(std::time::Duration::from_secs(30))
        .build()
        .expect("failed to build proxy HTTP client");

    tauri::Builder::default()
        // 单实例锁须最先注册：二次启动直接唤起已有实例的当前窗口后退出
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::reveal_current_window(app);
        }))
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        shortcuts::handle_shortcut(app, &shortcut);
                    }
                })
                .build(),
        )
        .plugin(
            tauri_plugin_log::Builder::default()
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Webview),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                        file_name: Some("deskradio".into()),
                    }),
                ])
                .level(log::LevelFilter::Info)
                .filter(|metadata| !metadata.target().starts_with("symphonia_codec_aac::aac"))
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepAll)
                .build(),
        )
        .manage(tray::WindowActions::default())
        .manage(commands::video_window::VideoWindowState::default())
        .manage({
            // 提前创建 wbi_cache，AppState 和 SendQueue 共享同一实例
            let wbi_cache = Arc::new(TokioMutex::new(WbiKeyCache::default()));
            AppState {
            credential: TokioMutex::new(None),
            sending_credential: TokioMutex::new(None),
            credentials: std::sync::Mutex::new(HashMap::new()),
            active_account_id: std::sync::Mutex::new(None),
            account_metas: std::sync::Mutex::new(HashMap::new()),
            wbi_cache: wbi_cache.clone(),
            ws_client: TokioMutex::new(None),
            main_window_creation: TokioMutex::new(()),
            danmaku_exit_target: TokioMutex::default(),
            auto_sender: TokioMutex::new(AutoSenderState { shutdown_tx: None }),
            auto_like: TokioMutex::new(AutoLikeState { shutdown_tx: None }),
            db: Arc::new(StdMutex::new(None)),
            send_queue: Arc::new(TokioMutex::new(None)),
            proxy_client: proxy_client.clone(),
            stream_proxy: Arc::new(StreamProxyServer::new(proxy_client)),
            live_audio: TokioMutex::default(),
            stt_manager: Arc::new(TokioMutex::new(None)),
            singing_state: Arc::new(StdMutex::new(stt::SingingTracker::new())),
            audio_hub: Arc::new(TokioMutex::new(None)),
            stt_download_job: commands::stt_download::initial_job_slot(),
            video_stt_cache: Arc::new(StdMutex::new(HashMap::new())),
            video_stt_job: Arc::new(TokioMutex::new(None)),
            window_docks: std::sync::Mutex::new(HashMap::new()),
            dock_cooldowns: std::sync::Mutex::new(std::collections::HashSet::new()),
            dock_auto_arm: std::sync::Mutex::new(std::collections::HashSet::new()),
            danmaku_input_only: std::sync::atomic::AtomicBool::new(false),
            dock_enabled: std::sync::atomic::AtomicBool::new(true),
            auto_theme_from_background: std::sync::atomic::AtomicBool::new(false),
            danmaku_emote_panel: std::sync::atomic::AtomicBool::new(false),
            danmaku_emote_saved: std::sync::Mutex::new(None),
            danmaku_stealth: std::sync::Mutex::new(HashMap::new()),
            shortcut_errors: std::sync::Mutex::new(Vec::new()),
            live_status: tokio::sync::watch::Sender::default(),
            live_context: std::sync::Mutex::new(ai::context::LiveContext::new()),
            ai_pending_confirm: std::sync::Mutex::new(ai::confirm::ConfirmRegistry::default()),
            ai_frame_requests: std::sync::Mutex::new(ai::frame::FrameRegistry::default()),
            live_frame_lock: TokioMutex::new(()),
            mcp_server: Arc::new(TokioMutex::new(None)),
            live_watch: ai::watch::WatchManager::new(),
            transcript_bus: {
                let (sender, _receiver) = tokio::sync::broadcast::channel(256);
                sender
            },
            ai_insights: std::sync::Mutex::new(ai::insights::AiInsightStore::new()),
            ai_internal_status: std::sync::Mutex::new(ai::internal::InternalAiStatus::default()),
            brand_accent: std::sync::Mutex::new(None),
        }
        })
        .setup(|app| {
            // 虚拟直播间（环境变量 BILIDANMU_MOCK=1 启用，见 bili::mock 模块说明）
            if bili::mock::is_enabled() {
                bili::mock::spawn();
            }

            // 侧边吸附仅弹幕窗口挂接（在 open_danmaku_window 创建时 attach）；
            // 主页面窗口不参与吸附（见 window_dock::is_dockable）。

            if let Ok(connection) = db::open_database(app.handle()) {
                let state = app.state::<AppState>();
                let state = state.inner();
                if let Ok(mut db) = state.db.lock() {
                    *db = Some(connection);
                }
            }
            tray::create_tray(app)?;

            // 数据库就绪后按设置注册全局快捷键（未绑定的动作跳过）
            shortcuts::apply_shortcuts(app.handle());

            // 静默启动只初始化原生托盘和后台服务，首次需要界面时才创建 WebView。
            let (silent_start, startup_danmaku) = {
                let state = app.state::<AppState>();
                let settings = settings_store::load_settings(state.inner()).ok();
                let silent_start = settings
                    .as_ref()
                    .map(|settings| settings.silent_start)
                    .unwrap_or(false);
                let startup_danmaku = settings
                    .as_ref()
                    .map(|settings| settings.startup_view.as_str() == "danmaku")
                    .unwrap_or(true);
                // 收起条开关的内存镜像：吸附几何与轮询要读它
                let dock_enabled = settings
                    .as_ref()
                    .map(|settings| settings.appearance.danmaku_window.dock_enabled)
                    .unwrap_or(true);
                state
                    .dock_enabled
                    .store(dock_enabled, std::sync::atomic::Ordering::Relaxed);
                // 背景跟随开关的内存镜像：分区采样高频读它
                let auto_theme = settings
                    .as_ref()
                    .map(|settings| settings.appearance.auto_theme_from_background)
                    .unwrap_or(false);
                state
                    .auto_theme_from_background
                    .store(auto_theme, std::sync::atomic::Ordering::Relaxed);
                if silent_start {
                    if let Some(settings) = &settings {
                        brand_icon::apply_startup_accent(app.handle(), settings);
                    }
                }
                (silent_start, startup_danmaku)
            };

            // 初始化发送队列（异步，等待 Tokio 运行时就绪）
            {
                let state = app.state::<AppState>();
                let proxy_client = state.proxy_client.clone();
                let wbi_cache = state.wbi_cache.clone();
                let send_queue_slot = state.send_queue.clone();
                drop(state);
                tauri::async_runtime::spawn(async move {
                    let queue = send_queue::SendQueue::new(proxy_client, wbi_cache, 1000);
                    *send_queue_slot.lock().await = Some(queue);
                    log::info!("发送队列已初始化");
                });
            }

            // 独立 2s CED 声学活动检测：复用 StreamProxy 音频分流，不依赖 STT 是否开启
            if let Ok(resources) = app.path().resource_dir() {
                let state = app.state::<AppState>();
                let stream_proxy = state.stream_proxy.clone();
                let singing_state = state.singing_state.clone();
                let audio_hub_slot = state.audio_hub.clone();
                drop(state);
                let room_app = app.handle().clone();
                let room_id_fn = Arc::new(move || {
                    let st = room_app.state::<AppState>();
                    st.live_context.lock().ok().and_then(|c| c.room_id)
                });
                let detector_dir = resources.join("resources/ced");
                tauri::async_runtime::spawn(async move {
                    let hub = stt::AudioTeeHub::start(
                        stream_proxy,
                        detector_dir,
                        singing_state,
                        room_id_fn,
                    )
                    .await;
                    *audio_hub_slot.lock().await = Some(hub);
                });
            }

            // 周期拉取已保存房间的开播状态缓存，驱动托盘"仅显示开播中"的直播间子菜单
            {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        let changed = commands::room::refresh_live_status_cache(&app_handle).await;
                        if changed {
                            let _ = tray::refresh_tray(&app_handle);
                            // 标题随轮询刷新后落库，通知两个窗口重读房间列表，
                            // 否则列表与弹幕窗标题栏会一直停留在加入时的旧标题
                            use tauri::Emitter;
                            let _ = app_handle.emit("rooms-updated", ());
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    }
                });
            }

            // 尝试从本地存储恢复所有登录凭据
            if let Ok(cookies) = credential_store::load_all_cookies(app.handle()) {
                if !cookies.is_empty() {
                    let state = app.state::<AppState>();
                    let state = state.inner();

                    // 加载活跃账号 ID
                    let active_id = credential_store::load_active_account_id(app.handle()).ok().flatten();

                    // 加载 access_keys
                    let access_keys = credential_store::load_all_access_keys(app.handle()).unwrap_or_default();

                    // 解析所有账号
                    let mut credentials_map: HashMap<String, BiliCredential> = HashMap::new();
                    for (uid, cookie) in &cookies {
                        let mut parsed = BiliCredential::from_cookie_str(cookie);
                        ensure_buvid(&mut parsed);
                        if let Some(ak) = access_keys.get(uid) {
                            parsed.access_key = Some(ak.clone());
                        }
                        if parsed.validate_for_send().is_ok() {
                            credentials_map.insert(uid.clone(), parsed);
                        }
                    }

                    *state.credentials.lock().unwrap() = credentials_map.clone();

                    // 加载账号元数据
                    if let Ok(metas) = credential_store::load_account_metas(app.handle()) {
                        *state.account_metas.lock().unwrap() = metas;
                    }

                    // 激活上次使用的账号
                    let active_uid = active_id
                        .filter(|id| credentials_map.contains_key(id));
                    if let Some(uid) = active_uid {
                        if let Some(cred) = credentials_map.get(&uid) {
                            // 在启动阶段使用 try_lock（此时 tokio runtime 尚未完全就绪）
                            // 如果 try_lock 失败，restore_login 命令会从磁盘重新加载
                            if let Ok(mut credential) = state.credential.try_lock() {
                                *credential = Some(cred.clone());
                            }
                            *state.active_account_id.lock().unwrap() = Some(uid.clone());
                        }
                    }
                }
            }

            let _ = tray::refresh_tray(app.handle());

            // 后台刷新所有房间信息（标题、封面等）
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                commands::room::refresh_all_rooms(app_handle).await;
            });

            // AI 专用日志：启动时轮转过大文件并记录当前工具清单
            ai::audit::log_startup(app.handle());

            // 内置 AI 解读：后台轮询配置与当前直播间数据，定时把聚合后的弹幕/字幕交给模型并写入 AI Tab
            ai::internal::spawn_runner(app.handle().clone());

            // MCP server：默认随应用启动，供外部 AI 客户端连入。
            // 绑定失败只降级（AIPage 显示错误），不影响应用其余功能
            {
                let state = app.state::<AppState>();
                if ai::policy::load_mcp_enabled(state.inner()) {
                    let app_handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        match mcp::server::spawn_server(app_handle).await {
                            Ok(status) if status.running => {
                                log::info!("[mcp] 就绪：{}", status.endpoint)
                            }
                            Ok(status) => log::warn!(
                                "[mcp] 未启动：{}",
                                status.error.unwrap_or_else(|| "未知原因".into())
                            ),
                            Err(error) => log::error!("[mcp] 启动失败：{error}"),
                        }
                    });
                }
            }

            tray::initialize_window(app.handle(), silent_start, startup_danmaku);
            if silent_start {
                log::info!("静默启动：原生托盘就绪，首次使用窗口时创建界面");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            fullscreen_input::on_window_event(window, event);
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    // 关闭即隐藏（不断连/不退出）：主窗口按设置隐藏到托盘，两个弹幕小窗
                    // 一律隐藏到托盘。真正断开直播间/关闭弹幕模式走各自退出按钮的 destroy 路径。
                    let label = window.label();
                    if label == "main"
                        || label == commands::room::DANMAKU_WINDOW_LABEL
                        || label == commands::video_window::LABEL
                    {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                // 弹幕小窗（直播 + 视频）几何持久化：Resized/Moved 事件防抖落盘
                // （吸附态由 window_state 自行取吸附前几何；位置为物理像素，尺寸换算为逻辑像素）
                WindowEvent::Resized(_) => {
                    if window_state::is_persisted_window(window.label()) {
                        window_state::on_geometry_changed(window.app_handle(), window.label());
                    }
                }
                WindowEvent::Moved(_) => {
                    if window_state::is_persisted_window(window.label()) {
                        window_state::on_geometry_changed(window.app_handle(), window.label());
                        // 仅输入框模式没有标题栏、也没有可抓的空白区，拖出屏幕就再也拿不回来：
                        // 拖动停稳后把窗口夹回工作区（拖动过程中不动，避免和用户的手抢位置）
                        let state = window.app_handle().state::<AppState>();
                        if window_state::input_only_active(state.inner(), window.label()) {
                            window_state::schedule_clamp_into_work_area(
                                window.app_handle(),
                                window.label(),
                            );
                        }
                    }
                }
                // 窗口销毁时清理其侧边吸附残留（DockState/冷却/轮询任务），
                // 避免同 label 重建窗口时被上一世的吸附态劫持
                WindowEvent::Destroyed => {
                    window_dock::cleanup(window.label(), window.app_handle());
                    window_stealth::cleanup(window.label(), window.app_handle());
                    // 弹幕窗口销毁时清理表情面板残留状态，避免同 label 重建后被上一世劫持
                    if window.label() == commands::room::DANMAKU_WINDOW_LABEL {
                        let state = window.app_handle().state::<AppState>();
                        state
                            .danmaku_emote_panel
                            .store(false, std::sync::atomic::Ordering::Relaxed);
                        *state
                            .danmaku_emote_saved
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) = None;
                        // 兜底通知：销毁弹幕窗的路径不止 exit_room（前端失败时会直接
                        // destroy 窗口），确保主窗口知道已离开直播间、视频保持暂停
                        use tauri::Emitter;
                        let _ = window
                            .app_handle()
                            .emit_to("main", "room-exited", 0u64);
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            fullscreen_input::can_begin_fullscreen_input,
            fullscreen_input::begin_fullscreen_input,
            fullscreen_input::ready_fullscreen_input,
            fullscreen_input::update_fullscreen_input_draft,
            fullscreen_input::finish_fullscreen_input,
            fullscreen_input::cancel_fullscreen_input,
            commands::video_window::open_video_danmaku_window,
            commands::video_window::close_video_danmaku_window,
            commands::video_window::publish_video_playback,
            commands::video_window::get_video_playback,
            commands::video_window::control_video_playback,
            commands::video::get_video_danmaku,
            commands::video::send_video_danmaku,
            commands::audio::prepare_audio_device_list,
            commands::auth::login_by_tv_qr,
            commands::auth::poll_tv_qr,
            commands::auth::restore_login,
            commands::auth::remove_account,
            commands::auth::switch_account,
            commands::auth::switch_sending_account,
            commands::auth::get_sending_account_id,
            commands::auth::list_accounts,
            commands::auth::switch_to_anonymous,
            commands::auth::refresh_account_info,
            commands::auth::refresh_cookie,
            commands::room::search_room,
            commands::room::add_room,
            commands::room::remove_room,
            commands::room::set_live_audio_playback,
            commands::room::get_room_info,
            commands::live_frame::capture_live_snapshot,
            commands::live_frame::copy_live_snapshot,
            commands::room::get_rooms,
            commands::room::get_live_time,
            commands::room::is_mock_enabled,
            commands::room::get_emoticons,
            commands::room::clear_emoticon_cache,
            commands::room::clear_room_emoticon_cache,
            commands::room::clear_room_specific_emoticons,
            commands::room::get_favorite_emoticons,
            commands::room::add_favorite_emoticon,
            commands::room::remove_favorite_emoticon,
            commands::room::update_favorite_order,
            commands::room::open_danmaku_window,
            commands::room::room_entry_action,
            commands::room::switch_room,
            commands::room::get_danmaku_input_only,
            commands::room::sample_background_grid,
            window_shell::set_danmaku_glass,
            window_shell::set_danmaku_glass_clip,
            commands::room::set_danmaku_input_only,
            commands::room::set_danmaku_input_only_emotes,
            shortcuts::get_shortcut_errors,
            commands::room::reorder_rooms,
            commands::room::get_follow_lives,
            commands::video::get_video_info,
            commands::video::get_video_audio,
            commands::video::stop_video_audio,
            commands::video::list_fav_folders,
            commands::video::list_fav_resources,
            commands::video::get_video_subtitle,
            commands::video::get_video_comments,
            commands::video::search_videos,
            commands::video::list_watch_later,
            commands::video::remove_watch_later,
            commands::video::like_comment,
            commands::video::add_video_comment,
            commands::video::get_comment_replies,
            commands::video_stt::get_video_stt,
            commands::video_stt::start_video_stt,
            commands::video_stt::stop_video_stt,
            commands::video_stt::clear_video_stt,
            commands::room::exit_room,
            window_dock::dock_expand,
            window_dock::dock_apply_expand,
            window_dock::dock_collapse,
            window_dock::dock_exit,
            window_dock::get_dock_state,
            window_stealth::set_danmaku_stealth,
            window_stealth::get_danmaku_stealth,
            commands::room::get_audio_stream_url,
            commands::room::clear_audio_stream,
            commands::room::get_rooms_live_status,
            commands::danmaku::send_danmaku,
            commands::danmaku::send_emoticon,
            commands::danmaku::send_like,
            commands::danmaku::start_auto_send,
            commands::danmaku::stop_auto_send,
            commands::danmaku::start_auto_like,
            commands::danmaku::stop_auto_like,
            commands::gift::get_room_gifts,
            commands::gift::get_gift_bag,
            commands::gift::get_gift_wallet,
            commands::gift::send_gift,
            commands::websocket::connect_danmaku_stream,
            commands::websocket::disconnect_danmaku_stream,
            commands::proxy::proxy_image,
            commands::proxy::clear_image_cache,
            commands::proxy::get_cache_stats,
            commands::settings::get_settings,
            commands::settings::set_locale,
            commands::settings::update_settings,
            commands::settings::is_stt_available,
            commands::selections::load_selections,
            commands::selections::save_selections,
            commands::stt::start_stt,
            commands::stt::stop_stt,
            commands::stt::switch_stt_model,
            commands::stt::get_stt_model_dir,
            commands::stt::list_stt_models,
            commands::stt::get_x_asr_hotword_info,
            commands::stt::open_stt_model_dir,
            commands::stt::set_stt_model_dir,
            commands::stt_download::list_available_stt_models,
            commands::stt_download::get_stt_model_download_status,
            commands::stt_download::start_stt_model_download,
            commands::stt_download::cancel_stt_model_download,
            commands::message_template::list_message_templates,
            commands::message_template::create_message_template,
            commands::message_template::update_message_template,
            commands::message_template::delete_message_template,
            commands::update::check_update,
            commands::download::download_file,
            commands::download::open_file_path,
            commands::log::open_log_dir,
            ai::commands::ai_get_permission_mode,
            ai::commands::ai_get_watch_max_minutes,
            brand_icon::set_brand_accent,
            ai::commands::ai_memory_get,
            ai::commands::ai_memory_set,
            ai::commands::ai_memory_delete,
            ai::commands::ai_set_watch_max_minutes,
            ai::commands::ai_set_permission_mode,
            ai::commands::ai_confirm_response,
            ai::commands::ai_submit_live_frame,
            ai::commands::ai_live_frame_failed,
            ai::commands::ai_mcp_status,
            ai::commands::ai_mcp_start,
            ai::commands::ai_mcp_stop,
            ai::commands::ai_mcp_token,
            ai::commands::ai_mcp_regenerate_token,
            ai::commands::ai_insights_list,
            ai::commands::ai_insights_clear,
            ai::commands::ai_ask,
            ai::commands::ai_internal_config_get,
            ai::commands::ai_internal_config_set,
            ai::commands::ai_internal_status,
            ai::commands::ai_internal_default_prompt,
            ai::commands::ai_internal_test,
            ai::commands::ai_internal_availability,
            ai::commands::ai_internal_models,
            tray::quit_app_cmd,
            tray::main_window_events_ready
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { code: None, api, .. } = event {
                // 托盘驻留不需要窗口。只有显式退出时才随最后一个窗口关闭。
                if !tray::is_quitting(app) {
                    api.prevent_exit();
                }
            }
        });
}
