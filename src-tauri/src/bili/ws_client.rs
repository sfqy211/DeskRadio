use crate::bili::api::BiliApiClient;
use crate::bili::protocol::{
    auth_packet, decode_packets, heartbeat_packet, parse_danmaku_command, parse_danmaku_events,
    ParsedPacket,
};
use crate::bili::credential::BiliCredential;
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;
use tokio::time::{sleep, Duration};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub struct DanmakuWsClient {
    shutdown_tx: Option<oneshot::Sender<()>>,
    connection_abort: Option<tokio::task::AbortHandle>,
    room_id: u64,
}

impl DanmakuWsClient {
    pub fn new() -> Self {
        Self {
            shutdown_tx: None,
            connection_abort: None,
            room_id: 0,
        }
    }

    pub async fn connect(
        &mut self,
        app: AppHandle,
        api: BiliApiClient,
        room_id: u64,
        credential: Option<BiliCredential>,
    ) -> Result<(), String> {
        self.disconnect().await;
        self.room_id = room_id;

        let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
        self.shutdown_tx = Some(shutdown_tx);

        let app_handle = app.clone();
        let connection_task = tokio::spawn(async move {
            let backoffs = [5u64, 10, 30, 60];
            let mut attempt = 0usize;

            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => {
                        let _ = app_handle.emit("ws-disconnected", serde_json::json!({"reason": "manual"}));
                        break;
                    }
                    result = run_connection(app_handle.clone(), api.clone(), room_id, credential.clone()) => {
                        match result {
                            Ok(()) => break,
                            Err(error) => {
                                let wait_sec = backoffs[attempt.min(backoffs.len() - 1)];
                                let _ = app_handle.emit("danmaku-error", serde_json::json!({
                                    "message": error,
                                    "retryInSeconds": wait_sec,
                                }));
                                attempt = attempt.saturating_add(1);
                                sleep(Duration::from_secs(wait_sec)).await;
                            }
                        }
                    }
                }
            }
        });

        self.connection_abort = Some(connection_task.abort_handle());
        Ok(())
    }

    pub async fn disconnect(&mut self) {
        if let Some(abort) = self.connection_abort.take() {
            if !abort.is_finished() {
                abort.abort();
            }
        }
        if let Some(shutdown_tx) = self.shutdown_tx.take() {
            let _ = shutdown_tx.send(());
        }
    }
}


async fn run_connection(
    app: AppHandle,
    api: BiliApiClient,
    room_id: u64,
    credential: Option<BiliCredential>,
) -> Result<(), String> {
    // 虚拟直播间（保留房间号 0，需 BILIDANMU_MOCK 启用）：直连本地 mock 服务器，
    // 跳过 B 站 API 解析；token 用占位值，mock 服务器不校验
    let mock = room_id == crate::bili::mock::MOCK_ROOM_ID && crate::bili::mock::is_enabled();

    // 解析真实房间号和主播 UID，用于心跳上报
    let (url, token, real_room_id, up_id) = if mock {
        (
            format!("ws://127.0.0.1:{}/sub", crate::bili::mock::MOCK_WS_PORT),
            "mock".to_string(),
            room_id,
            0,
        )
    } else {
        let (real_room_id, up_id) = match api.get_room_info(room_id).await {
            Ok(info) => {
                let rid = info.room.room_id;
                let uid = info.room.uid.unwrap_or(0);
                if rid != room_id {
                    log::info!("[ws] 短号 {room_id} → 真实房间号 {rid}");
                }
                (rid, uid)
            }
            Err(_) => (room_id, 0),
        };

        let danmu_info = api.get_danmu_info(room_id).await?;
        let data = danmu_info
            .get("data")
            .ok_or_else(|| "弹幕信息缺少 data 字段".to_string())?;
        let token = data
            .get("token")
            .and_then(Value::as_str)
            .ok_or_else(|| "弹幕信息缺少 token".to_string())?;
        let hosts = data
            .get("host_list")
            .and_then(Value::as_array)
            .ok_or_else(|| "弹幕信息缺少 host_list".to_string())?;
        let host = select_best_danmu_host(hosts).await
            .ok_or_else(|| "host_list 中没有可用主机".to_string())?;
        let ws_host = host
            .get("host")
            .and_then(Value::as_str)
            .ok_or_else(|| "host_list 缺少 host".to_string())?;
        let wss_port = host
            .get("wss_port")
            .and_then(Value::as_u64)
            .unwrap_or(443);

        (
            format!("wss://{ws_host}:{wss_port}/sub"),
            token.to_string(),
            real_room_id,
            up_id,
        )
    };

    let (stream, _) = connect_async(&url).await.map_err(|error| error.to_string())?;
    let (mut writer, mut reader) = stream.split();

    let uid = credential
        .as_ref()
        .and_then(|value| value.dede_user_id.as_deref())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let buvid = credential
        .as_ref()
        .and_then(|value| value.buvid3.as_deref())
        .unwrap_or("buvid-missing");

    writer
        .send(Message::Binary(auth_packet(room_id, uid, buvid, &token)?.into()))
        .await
        .map_err(|error| error.to_string())?;

    let auth_frame = reader
        .next()
        .await
        .ok_or_else(|| "未收到认证回复".to_string())?
        .map_err(|error| error.to_string())?;

    let auth_bytes = match auth_frame {
        Message::Binary(bytes) => bytes,
        _ => return Err("认证回复不是二进制消息".to_string()),
    };

    let packets = decode_packets(&auth_bytes)?;
    let auth_ok = packets.iter().any(|packet| match packet {
        ParsedPacket::AuthReply(payload) => payload.get("code").and_then(Value::as_i64) == Some(0),
        _ => false,
    });

    if !auth_ok {
        return Err("弹幕认证失败".to_string());
    }

    let _ = app.emit("ws-connected", serde_json::json!({"roomId": room_id}));
    // 直播间上下文的连接状态与房间号同步给 Rust 侧缓冲（MCP server 读它）
    if let Some(state) = app.try_state::<crate::AppState>() {
        if let Ok(mut context) = state.live_context.lock() {
            context.reset_for_room(room_id);
            context.connected = true;
        }
        if let Ok(mut singing) = state.singing_state.lock() {
            singing.reset_for_room(Some(room_id));
        }
    }
    writer
        .send(Message::Binary(heartbeat_packet()?.into()))
        .await
        .map_err(|error| error.to_string())?;

    // 与收包循环同属连接任务，取消连接时读写两端一起释放。
    let socket_heartbeat = async move {
        loop {
            sleep(Duration::from_secs(30)).await;
            writer
                .send(Message::Binary(heartbeat_packet()?.into()))
                .await
                .map_err(|error| error.to_string())?;
        }
    };

    // 消息处理循环
    let message_loop = async {
        // 高能榜缓存：uid -> rank（仅前 3 名）
        let mut online_rank_cache: std::collections::HashMap<u64, u8> = std::collections::HashMap::new();
        // 醒目留言去重窗口：同一笔 SC 会以 SUPER_CHAT_MESSAGE 与
        // SUPER_CHAT_MESSAGE_JPN 两种命令各下发一次（id 相同），
        // 不去重会在弹幕/礼物栏各显示两遍。
        let mut seen_super_chats = SuperChatDedupWindow::default();

        // 初始获取高能榜（后台异步，不阻塞消息循环）
        let (rank_tx, rank_rx) = tokio::sync::oneshot::channel::<std::collections::HashMap<u64, u8>>();
        if up_id > 0 {
            let client = api.client.clone();
            let rid = real_room_id;
            let uid = up_id;
            tokio::spawn(async move {
                let result = fetch_online_rank(&client, rid, uid).await;
                let _ = rank_tx.send(result);
            });
        }
        let mut rank_rx = Some(rank_rx);
        let mut rank_interval = tokio::time::interval(Duration::from_secs(60));
        rank_interval.tick().await; // 消耗第一次立即触发的 tick

        loop {
            tokio::select! {
                result = async { rank_rx.as_mut().unwrap().await }, if rank_rx.is_some() => {
                    rank_rx = None;
                    if let Ok(cache) = result {
                        if !cache.is_empty() {
                            log::info!("[ws] 高能榜初始加载成功: {cache:?}");
                            online_rank_cache = cache;
                        }
                    }
                }
                _ = rank_interval.tick() => {
                    if up_id > 0 {
                        let new_rank = fetch_online_rank(&api.client, real_room_id, up_id).await;
                        if !new_rank.is_empty() {
                            online_rank_cache = new_rank;
                        }
                    }
                }
                message = reader.next() => {
                    let Some(message) = message else { break; };
                    match message.map_err(|error| error.to_string())? {
                Message::Binary(bytes) => {
                    let packets = match decode_packets(&bytes) {
                        Ok(p) => p,
                        Err(e) => {
                            log::warn!("[ws] 帧解码失败: {e}");
                            continue;
                        }
                    };
                    for packet in packets {
                        match packet {
                            ParsedPacket::Command(command) => {
                                let cmd = command
                                    .get("cmd")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");

                                // 房间状态类命令由共享核心解析后再取字段，避免客户端
                                // 自己重写一遍 payload 结构（字段口径会随上游漂移）。
                                if cmd.starts_with("LIKE_INFO_V3_UPDATE") {
                                    if let Some(event) = parse_danmaku_command(&command, room_id) {
                                        let click_count = event.extra.likes.unwrap_or(0);
                                        if let Some(state) = app.try_state::<crate::AppState>() {
                                            if let Ok(mut context) = state.live_context.lock() {
                                                context.like_count = Some(click_count);
                                            }
                                        }
                                        let _ = app.emit(
                                            "like-count-update",
                                            serde_json::json!({
                                                "roomId": room_id,
                                                "clickCount": click_count,
                                            }),
                                        );
                                    }
                                } else if cmd.starts_with("ONLINE_RANK_V2") {
                                    // 更新高能榜缓存（仅记录前 3 名）
                                    if let Some(event) = parse_danmaku_command(&command, room_id) {
                                        if let Some(list) = event.extra.list.as_ref().and_then(Value::as_array) {
                                            online_rank_cache.clear();
                                            for item in list {
                                                let rank = item.get("rank").and_then(value_as_u64).unwrap_or(0) as u8;
                                                if rank >= 1 && rank <= 3 {
                                                    if let Some(uid) = item.get("uid").and_then(value_as_u64) {
                                                        online_rank_cache.insert(uid, rank);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } else if cmd.starts_with("ONLINE_RANK_COUNT") {
                                    if let Some(event) = parse_danmaku_command(&command, room_id) {
                                        let online_count = event.extra.online.unwrap_or(0);
                                        if let Some(state) = app.try_state::<crate::AppState>() {
                                            if let Ok(mut context) = state.live_context.lock() {
                                                context.online_count = Some(online_count);
                                            }
                                        }
                                        let _ = app.emit(
                                            "online-count-update",
                                            serde_json::json!({
                                                "roomId": room_id,
                                                "onlineCount": online_count,
                                            }),
                                        );
                                    }
                                } else if cmd.starts_with("STOP_LIVE_ROOM_LIST") {
                                    // 全站下播房间广播：仅当本房间出现在列表内才判定下播。
                                    // 该命令会推给所有直播间（列出的是其他房间），按前缀裸匹配会误报下播。
                                    let in_list = command
                                        .get("data")
                                        .and_then(|d| d.get("room_id_list"))
                                        .and_then(Value::as_array)
                                        .map(|rooms| {
                                            rooms.iter().filter_map(value_as_u64).any(|rid| {
                                                rid == real_room_id || rid == room_id
                                            })
                                        })
                                        .unwrap_or(false);
                                    if in_list {
                                        if let Some(mut event) =
                                            crate::bili::protocol::parse_live_status(
                                                &command, room_id, "preparing", "下播了",
                                            )
                                        {
                                            if let Some(&rank) = online_rank_cache.get(&event.uid) {
                                                event.contribution_rank = Some(rank);
                                            }
                                            push_live_context(&app, &event);
                                            let _ = app.emit("danmaku-received", &event);
                                        }
                                    }
                                } else if cmd.starts_with("ROOM_CHANGE") {
                                    // 主播直播中修改标题/分区：更新标题栏（不产生消息行）
                                    // 解析交给共享核心，标题、分区名与 ID 一次取全
                                    if let Some(event) = parse_danmaku_command(&command, room_id) {
                                        // 共享解析器原样保留下发文本，纯空白标题仍然要跳过
                                        let title = event.content.trim().to_string();
                                        if !title.is_empty() {
                                            if let Some(state) = app.try_state::<crate::AppState>() {
                                                if let Ok(mut context) = state.live_context.lock() {
                                                    context.title = Some(title.clone());
                                                }
                                            }
                                            let _ = app.emit(
                                                "room-title-changed",
                                                serde_json::json!({
                                                    "roomId": room_id,
                                                    "title": title,
                                                    "area": event.extra.area,
                                                    "parentArea": event.extra.parent_area,
                                                    "areaId": event.extra.area_id,
                                                    "parentAreaId": event.extra.parent_area_id,
                                                }),
                                            );
                                        }
                                    }
                                } else if cmd.starts_with("WATCHED_CHANGE") {
                                    // 累计看过人数（区别于实时在线人数）
                                    if let Some(event) = parse_danmaku_command(&command, room_id) {
                                        let watched = event.extra.watched.unwrap_or(0);
                                        if let Some(state) = app.try_state::<crate::AppState>() {
                                            if let Ok(mut context) = state.live_context.lock() {
                                                context.watched_count = Some(watched);
                                            }
                                        }
                                        let _ = app.emit(
                                            "watched-count-update",
                                            serde_json::json!({
                                                "roomId": room_id,
                                                "watchedCount": watched,
                                            }),
                                        );
                                    }
                                } else {
                                    // SEND_GIFT_V2 一条命令可产出多条事件，其余命令 0/1 条
                                    for mut event in parse_danmaku_events(&command, room_id) {
                                        // 同一笔醒目留言的普通/日语两种下发只保留第一条，
                                        // 后到的译文若更完整则补发一条译文更新事件
                                        match seen_super_chats.accept(&event) {
                                            ScDedup::Drop => continue,
                                            ScDedup::TranslationUpdate => {
                                                let _ = app.emit(
                                                    "danmaku-sc-translation",
                                                    serde_json::json!({
                                                        "roomId": room_id,
                                                        "id": event.id,
                                                        "contentTrans": event.content_trans,
                                                    }),
                                                );
                                                continue;
                                            }
                                            ScDedup::Forward => {}
                                        }
                                        // 查询高能榜排名（所有消息类型均适用）
                                        if let Some(&rank) = online_rank_cache.get(&event.uid) {
                                            event.contribution_rank = Some(rank);
                                        }
                                        push_live_context(&app, &event);
                                        let _ = app.emit("danmaku-received", &event);
                                    }
                                }
                            }
                            ParsedPacket::HeartbeatReply(popularity) => {
                                if let Some(state) = app.try_state::<crate::AppState>() {
                                    if let Ok(mut context) = state.live_context.lock() {
                                        context.popularity = Some(popularity as u64);
                                    }
                                }
                                let _ = app.emit("ws-heartbeat", serde_json::json!({"popularity": popularity}));
                            }
                            ParsedPacket::AuthReply(_) => {}
                        }
                    }
                }
                Message::Close(frame) => {
                    let reason = frame.map(|value| value.reason.to_string()).unwrap_or_else(|| "closed".to_string());
                    mark_context_disconnected(&app);
                    let _ = app.emit("ws-disconnected", serde_json::json!({"reason": reason}));
                    return Err("连接已关闭".to_string());
                }
                _ => {}
            }
                }
            }
        }

        mark_context_disconnected(&app);
        let _ = app.emit("ws-disconnected", serde_json::json!({"reason": "socket ended"}));
        Err("WebSocket 连接结束".to_string())
    };
    // 判断是否为匿名模式（无 SESSDATA）
    let has_sessdata = credential.as_ref().map_or(false, |c| c.has_sessdata());

    if has_sessdata && !mock {
        // 已登录模式：启动心跳上报，同时处理消息（虚拟直播间无真实房间，跳过上报）
        let heartbeat_credential = credential.clone();
        let heartbeat_client = reqwest::Client::builder()
            .http1_only()
            .build()
            .unwrap_or_else(|_| api.client.clone());
        let heartbeat_fut = async move {
            use rand::Rng;
            let cred = heartbeat_credential.expect("has_sessdata 为 true 时 credential 必须存在");
            let session_uuid = uuid::Uuid::new_v4().to_string();
            let click_id = uuid::Uuid::new_v4().to_string();
            let access_key = cred.access_key.clone().unwrap_or_default();
            let buvid: String = (0..37).map(|_| rand::thread_rng().gen_range(b'A'..=b'Z') as char).collect();
            let gu_id: String = (0..43).map(|_| rand::thread_rng().gen_range(b'a'..=b'z') as char).collect();
            let visit_id: String = (0..32).map(|_| rand::thread_rng().gen_range(b'a'..=b'z') as char).collect();
            log::info!("[heartbeat] 心跳任务启动, room={real_room_id}, up={up_id}, has_access_key={}", !access_key.is_empty());
            let mut interval = 60u64;
            loop {
                interval = super::heartbeat::send_heartbeat(
                    &heartbeat_client,
                    &cred,
                    real_room_id,
                    up_id,
                    interval,
                    &session_uuid,
                    &click_id,
                    &access_key,
                    &buvid,
                    &gu_id,
                    &visit_id,
                )
                .await;
                sleep(Duration::from_secs(interval)).await;
            }
        };

        tokio::select! {
            result = socket_heartbeat => result,
            _ = heartbeat_fut => {
                log::info!("[heartbeat] 心跳任务结束, room={real_room_id}");
                Err("心跳任务结束".to_string())
            }
            msg_result = message_loop => msg_result
        }
    } else {
        // 匿名模式继续发送 WebSocket 心跳，不向 HTTP 接口上报观看时长。
        tokio::select! {
            result = socket_heartbeat => result,
            result = message_loop => result,
        }
    }
}

fn value_as_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|number| u64::try_from(number).ok()))
        .or_else(|| value.as_str().and_then(|number| number.parse::<u64>().ok()))
}

/// 通过 HTTP API 获取直播间高能榜前 3 名，返回 uid -> rank 映射
async fn fetch_online_rank(
    client: &reqwest::Client,
    room_id: u64,
    ruid: u64,
) -> std::collections::HashMap<u64, u8> {
    let mut map = std::collections::HashMap::new();
    let url = format!(
        "https://api.live.bilibili.com/xlive/general-interface/v1/rank/getOnlineGoldRank?roomId={room_id}&ruid={ruid}&page=1&pageSize=3"
    );
    let json: Value = match client.get(&url).send().await {
        Ok(resp) => match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                log::debug!("[ws] 高能榜 JSON 解析失败: {e}");
                return map;
            }
        },
        Err(e) => {
            log::debug!("[ws] 高能榜请求失败: {e}");
            return map;
        }
    };
    if json.get("code").and_then(Value::as_i64) != Some(0) {
        return map;
    }
    if let Some(items) = json
        .get("data")
        .and_then(|d| d.get("OnlineRankItem"))
        .and_then(Value::as_array)
    {
        for item in items {
            let rank = item.get("userRank").and_then(value_as_u64).unwrap_or(0) as u8;
            if rank >= 1 && rank <= 3 {
                if let Some(uid) = item.get("uid").and_then(value_as_u64) {
                    map.insert(uid, rank);
                }
            }
        }
    }
    map
}

/// 探测单个弹幕主机的 TCP 连接延迟；失败或超时返回 None。
async fn probe_host_latency(host: &str, port: u64) -> Option<Duration> {
    let addr = format!("{host}:{port}");
    let start = std::time::Instant::now();
    match tokio::time::timeout(
        Duration::from_millis(DANMU_HOST_PROBE_TIMEOUT_MS),
        tokio::net::TcpStream::connect(&addr),
    )
    .await
    {
        Ok(Ok(_stream)) => Some(start.elapsed()),
        Ok(Err(error)) => {
            log::debug!("[ws] 主机探测失败 {addr}: {error}");
            None
        }
        Err(_) => {
            log::debug!("[ws] 主机探测超时 {addr}");
            None
        }
    }
}

/// 从 host_list 中并发探测并选出延迟最低的主机；全部失败时回退首个（保持旧行为）。
/// 多主机选择可避开个别 CDN 节点不通/高延迟导致的连接慢或反复重连。
pub(crate) async fn select_best_danmu_host(hosts: &[Value]) -> Option<&Value> {
    if hosts.len() <= 1 {
        return hosts.first();
    }
    let probes = hosts.iter().map(|host| async move {
        let name = host.get("host").and_then(Value::as_str).unwrap_or_default();
        let port = host.get("wss_port").and_then(Value::as_u64).unwrap_or(443);
        let latency = probe_host_latency(name, port).await;
        (host, latency)
    });
    let results = futures_util::future::join_all(probes).await;

    let mut best: Option<(&Value, Duration)> = None;
    for (host, latency) in results {
        let Some(latency) = latency else { continue };
        let name = host.get("host").and_then(Value::as_str).unwrap_or_default();
        log::debug!("[ws] 主机探测 {name} {}ms", latency.as_millis());
        if best.is_none_or(|(_, best_latency)| latency < best_latency) {
            best = Some((host, latency));
        }
    }
    match best {
        Some((host, latency)) => {
            log::info!(
                "[ws] 选用弹幕主机 {} ({}ms)",
                host.get("host").and_then(Value::as_str).unwrap_or_default(),
                latency.as_millis()
            );
            Some(host)
        }
        None => {
            log::warn!("[ws] 所有弹幕主机探测失败，回退首个");
            hosts.first()
        }
    }
}

/// 弹幕主机探测超时：与参考项目 JLiverTool 对齐
const DANMU_HOST_PROBE_TIMEOUT_MS: u64 = 1500;

/// SC 去重判定
enum ScDedup {
    /// 首次出现，正常转发
    Forward,
    /// 同一笔 SC 的重复下发且没有新译文，丢弃
    Drop,
    /// 同一笔 SC 的重复下发但带了译文，补发译文更新
    TranslationUpdate,
}

/// 醒目留言去重窗口：同一笔 SC 会以 `SUPER_CHAT_MESSAGE` 与
/// `SUPER_CHAT_MESSAGE_JPN` 两种命令各下发一次（`data.id` 相同）。
/// 不去重时弹幕栏/礼物栏会各显示两遍。
struct SuperChatDedupWindow {
    /// id → 已随正文展示过的译文（空串 = 尚无译文）
    seen: std::collections::HashMap<String, String>,
    order: std::collections::VecDeque<String>,
}

impl Default for SuperChatDedupWindow {
    fn default() -> Self {
        const CAPACITY: usize = 512;
        Self {
            seen: std::collections::HashMap::with_capacity(CAPACITY),
            order: std::collections::VecDeque::with_capacity(CAPACITY),
        }
    }
}

impl SuperChatDedupWindow {
    fn accept(&mut self, event: &crate::models::message::DanmakuEvent) -> ScDedup {
        if event.event_type != "superChat" {
            return ScDedup::Forward;
        }

        if let Some(shown) = self.seen.get_mut(&event.id) {
            // 重复下发：只有带来了新译文时才值得补发一次更新
            // （例如先到的是 message_trans 机翻，后到的是 message_jpn 翻译）
            let translation = event.content_trans.as_deref().unwrap_or("");
            if !translation.is_empty() && translation != shown {
                *shown = translation.to_string();
                return ScDedup::TranslationUpdate;
            }
            return ScDedup::Drop;
        }

        let key = event.id.clone();
        // 首条若自带译文（先到的是 JPN 变体），译文已随正文一起显示
        self.seen.insert(
            key.clone(),
            event.content_trans.clone().unwrap_or_default(),
        );
        self.order.push_back(key);
        // 窗口有界：超过容量后按到达顺序淘汰，长时间直播也不会无限增长
        if self.order.len() > 512 {
            if let Some(evicted) = self.order.pop_front() {
                self.seen.remove(&evicted);
            }
        }
        ScDedup::Forward
    }
}

/// 把已解析的事件写入 Rust 侧的直播间上下文缓冲。
///
/// 前端的 zustand store 只活在 webview 里，MCP server 读不到；这里同步留一份，
/// 让 `live_get_context` 这类工具能回答"刚才发生了什么"。
fn push_live_context(app: &AppHandle, event: &crate::models::message::DanmakuEvent) {
    if let Some(state) = app.try_state::<crate::AppState>() {
        if let Ok(mut context) = state.live_context.lock() {
            context.push(event);
        }
        // 开播/下播系统事件同步给内置解读的场次生命周期（下播触发整场总结并停止抓帧）
        if event.event_type == "live" || event.event_type == "preparing" {
            crate::ai::internal::record_live_lifecycle_event(
                state.inner(),
                &event.event_type,
                event.room_id,
            );
        }
    }
}

fn mark_context_disconnected(app: &AppHandle) {
    if let Some(state) = app.try_state::<crate::AppState>() {
        if let Ok(mut context) = state.live_context.lock() {
            context.disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::message::DanmakuEvent;

    fn sc(id: &str, content_trans: Option<&str>) -> DanmakuEvent {
        DanmakuEvent {
            id: id.to_string(),
            room_id: 1,
            event_type: "superChat".to_string(),
            username: "用户".to_string(),
            content: "正文".to_string(),
            content_trans: content_trans.map(str::to_string),
            timestamp: 100,
            avatar: None,
            medal: None,
            wealth_level: None,
            uid: 1,
            color: 16_777_215,
            guard_level: 0,
            is_admin: false,
            dm_type: 0,
            price: Some(30),
            gift_name: None,
            count: None,
            background_color: None,
            background_bottom_color: None,
            background_price_color: None,
            message_font_color: None,
            background_image: None,
            emots: None,
            emoticon_options: None,
            reply_uid: None,
            reply_username: None,
            contribution_rank: None,
            bubble_color: None,
            extra: Default::default(),
        }
    }

    #[test]
    fn same_super_chat_id_is_forwarded_only_once() {
        // 回归：同一笔 SC 的普通/日语两种下发会让弹幕窗显示两遍
        let mut window = SuperChatDedupWindow::default();
        assert!(matches!(window.accept(&sc("10", None)), ScDedup::Forward));
        assert!(matches!(window.accept(&sc("10", None)), ScDedup::Drop));
    }

    #[test]
    fn duplicate_with_translation_emits_translation_update_once() {
        let mut window = SuperChatDedupWindow::default();
        assert!(matches!(window.accept(&sc("10", None)), ScDedup::Forward));
        assert!(matches!(
            window.accept(&sc("10", Some("译文"))),
            ScDedup::TranslationUpdate
        ));
        // 同一条译文不重复推送
        assert!(matches!(
            window.accept(&sc("10", Some("译文"))),
            ScDedup::Drop
        ));
    }

    #[test]
    fn newer_translation_replaces_the_older_one() {
        // 先到机翻（message_trans），后到日语原文翻译（message_jpn）：后者应覆盖
        let mut window = SuperChatDedupWindow::default();
        assert!(matches!(window.accept(&sc("10", None)), ScDedup::Forward));
        assert!(matches!(
            window.accept(&sc("10", Some("机翻"))),
            ScDedup::TranslationUpdate
        ));
        assert!(matches!(
            window.accept(&sc("10", Some("人工译"))),
            ScDedup::TranslationUpdate
        ));
        assert!(matches!(
            window.accept(&sc("10", Some("人工译"))),
            ScDedup::Drop
        ));
    }

    #[test]
    fn first_arrival_with_translation_does_not_reemit_it() {
        let mut window = SuperChatDedupWindow::default();
        assert!(matches!(
            window.accept(&sc("10", Some("译文"))),
            ScDedup::Forward
        ));
        assert!(matches!(
            window.accept(&sc("10", Some("译文"))),
            ScDedup::Drop
        ));
    }

    #[test]
    fn different_ids_with_same_text_are_kept() {
        let mut window = SuperChatDedupWindow::default();
        assert!(matches!(window.accept(&sc("10", None)), ScDedup::Forward));
        assert!(matches!(window.accept(&sc("11", None)), ScDedup::Forward));
    }

    #[test]
    fn non_super_chat_events_bypass_the_window() {
        let mut window = SuperChatDedupWindow::default();
        let mut danmaku = sc("10", None);
        danmaku.event_type = "danmaku".to_string();
        assert!(matches!(window.accept(&danmaku), ScDedup::Forward));
        assert!(matches!(window.accept(&danmaku), ScDedup::Forward));
    }
}
