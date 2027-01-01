use crate::models::account::Credential;
use crate::bili::buvid::ensure_buvid;
use crate::bili::credential::{BiliCredential, ANONYMOUS_ACCOUNT_ID};
use crate::commands::build_api_client;
use crate::tray;
use crate::{credential_store, AppState};
use log::warn;
use tauri::{Emitter, State};

/// 登录请求的 User-Agent；内核负责建 client，只要求这个标识。
const USER_AGENT: &str = "Mozilla/5.0 DeskRadio/0.5";

async fn complete_login_with_cookie(
    app: &tauri::AppHandle,
    state: &State<'_, AppState>,
    cookie: String,
) -> Result<Credential, String> {
    let mut parsed = BiliCredential::from_cookie_str(&cookie);
    ensure_buvid(&mut parsed);
    parsed.validate_for_send()?;

    // 先通过 API 获取账号信息，确认 uid
    let api = build_api_client(Some(parsed.clone()), &state);
    let login_status = api.verify_login_status().await?;

    let uid = if let Some(ref account) = login_status.account {
        account.uid.to_string()
    } else {
        // fallback to DedeUserID from cookie
        parsed
            .dede_user_id
            .as_deref()
            .ok_or_else(|| "无法从 Cookie 中获取用户 ID".to_string())?
            .to_string()
    };

    // 保存到所有账号 map（登录只添加账号，不切换活跃账号）
    {
        let mut credentials = state.credentials.lock().unwrap();
        credentials.insert(uid.clone(), parsed.clone());
    }

    // 持久化保存 cookie
    credential_store::save_cookie(&app, &uid, &cookie)?;

    // 保存账号元数据（用户名、头像）用于托盘显示
    {
        let existing_expires = state.account_metas.lock().unwrap().get(&uid).and_then(|m| m.expires_at);
        let meta = credential_store::AccountMeta {
            username: if let Some(ref account) = login_status.account {
                account.username.clone()
            } else {
                format!("账号 {}", uid)
            },
            avatar: login_status.account.as_ref().and_then(|a| a.avatar.clone()),
            expires_at: existing_expires,
        };
        credential_store::save_account_meta(&app, &uid, &meta)?;
        let mut account_metas = state.account_metas.lock().unwrap();
        account_metas.insert(uid.clone(), meta);
    }

    // 清理旧版迁移残留的 "legacy" key
    {
        let mut cookies = credential_store::load_all_cookies(&app).unwrap_or_default();
        if cookies.remove("legacy").is_some() {
            credential_store::save_all_cookies(&app, &cookies)?;
        }
    }

    let _ = tray::refresh_tray(&app);

    let expires_at = state.account_metas.lock().unwrap().get(&uid).and_then(|m| m.expires_at);
    Ok(build_credential_from_login(&login_status, &parsed, expires_at))
}

// ── TV 扫码登录（获取 access_key） ──

#[tauri::command]
pub async fn login_by_tv_qr() -> Result<serde_json::Value, String> {
    // 扫码协议本身由共享内核实现，客户端只负责渲染二维码与账号管理。
    let qr = danmaku_kit::bili::login::request_tv_qr(USER_AGENT).await?;
    Ok(serde_json::json!({
        "url": qr.url,
        "authCode": qr.auth_code
    }))
}

#[tauri::command]
pub async fn poll_tv_qr(
    app: tauri::AppHandle,
    auth_code: String,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    // 轮询协议由共享内核实现；这里只把结果落成本地账号。
    let polled = danmaku_kit::bili::login::poll_tv_qr(USER_AGENT, &auth_code).await?;

    use danmaku_kit::bili::login::QrPollResult;
    let success = match polled {
        QrPollResult::Pending { message } => {
            return Ok(serde_json::json!({ "status": "pending", "message": message }))
        }
        QrPollResult::Scanned { message } => {
            return Ok(serde_json::json!({ "status": "scanned", "message": message }))
        }
        QrPollResult::Expired { message } => {
            return Ok(serde_json::json!({ "status": "expired", "message": message }))
        }
        QrPollResult::Success(success) => *success,
    };

    // 用解析好的 cookie 完成登录（设置凭据、持久化等）
    let mut credential = complete_login_with_cookie(&app, &state, success.cookie.clone()).await?;
    let uid_str = credential.uid.to_string();

    // 将 access_key 附加到凭据并持久化
    {
        let mut credentials = state.credentials.lock().unwrap();
        if let Some(c) = credentials.get_mut(&uid_str) {
            c.access_key = Some(success.access_token.clone());
        }
    }
    // 同步更新主凭据（如果当前活跃账号就是新登录的账号）
    {
        let mut cred = state.credential.lock().await;
        if let Some(c) = cred.as_mut() {
            c.access_key = Some(success.access_token.clone());
        }
    }
    let _ = credential_store::save_access_key(&app, &uid_str, &success.access_token);

    // 持久化 refresh_token
    if let Some(refresh_token) = success.refresh_token.as_deref() {
        if !refresh_token.is_empty() {
            let _ = credential_store::save_refresh_token(&app, &uid_str, refresh_token);
        }
    }

    // 更新 Cookie 过期时间到 AccountMeta
    if let Some(expires) = success.expires_at {
        if expires > 0 {
            let mut metas = state.account_metas.lock().unwrap();
            if let Some(meta) = metas.get_mut(&uid_str) {
                meta.expires_at = Some(expires);
            }
            let _ = credential_store::save_account_metas(&app, &metas);
            credential.expires_at = Some(expires);
        }
    }

    Ok(serde_json::json!({
        "status": "success",
        "message": "TV 扫码登录成功",
        "accessKey": success.access_token,
        "credential": credential,
    }))
}


/// 从登录状态和 BiliCredential 构建返回用的 Credential
fn build_credential_from_login(
    login_status: &crate::models::account::LoginStatus,
    cred: &BiliCredential,
    expires_at: Option<i64>,
) -> Credential {
    let mut credential = Credential::mock();
    if let Some(ref account) = login_status.account {
        credential.account_id = account.id.clone();
        credential.uid = account.uid;
        credential.username = account.username.clone();
        credential.avatar = account.avatar.clone();
    } else {
        credential.uid = cred
            .dede_user_id
            .as_deref()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        credential.username = "Bilibili 用户".to_string();
    }
    credential.expires_at = expires_at;
    credential
}

/// 应用启动时尝试恢复已保存的登录状态（所有账号）
#[tauri::command]
pub async fn restore_login(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<Credential>, String> {
    // 检查当前是否处于匿名模式（新窗口需要同步状态）
    let is_anonymous = state.active_account_id.lock().unwrap().as_deref() == Some(ANONYMOUS_ACCOUNT_ID);
    if is_anonymous {
        // 只需知道"是否有活跃凭据"，凭据本身不再回传前端
        if state.credential.lock().await.is_some() {
            return Ok(Some(Credential {
                account_id: ANONYMOUS_ACCOUNT_ID.to_string(),
                uid: 0,
                username: "匿名模式".to_string(),
                avatar: None,
                expires_at: None,
            }));
        }
    }

    // 先检查 AppState 中是否已有凭据（setup 阶段加载的）
    let existing = state.credential.lock().await.clone();
    let setup_done = !state.credentials.lock().unwrap().is_empty();

    let parsed = if existing.is_some() && setup_done {
        existing.unwrap()
    } else {
        // AppState 中没有活跃凭据或凭据 map 为空，尝试从本地存储加载所有账号
        let cookies = credential_store::load_all_cookies(&app)?;
            if cookies.is_empty() {
                return Ok(None);
            }

            // 检查是否有活跃账号 ID
            let active_id = credential_store::load_active_account_id(&app).ok().flatten();

            // 找到要激活的账号
            let (uid_to_activate, cookie_to_load) = match active_id {
                Some(ref id) if cookies.contains_key(id) => {
                    (id.clone(), cookies.get(id).cloned())
                }
                _ => {
                    // 没有活跃账号或活跃账号丢失，取第一个
                    let (uid, cookie) = cookies.iter().next()
                        .map(|(k, v)| (k.clone(), Some(v.clone())))
                        .unwrap_or_default();
                    if uid.is_empty() {
                        return Ok(None);
                    }
                    (uid, cookie)
                }
            };

            let cookie = cookie_to_load.ok_or_else(|| "无法加载账号 Cookie".to_string())?;
            let mut cred = BiliCredential::from_cookie_str(&cookie);
            ensure_buvid(&mut cred);
            // 加载保存的 access_key
            if let Ok(Some(ak)) = credential_store::load_access_key(&app, &uid_to_activate) {
                cred.access_key = Some(ak);
            }
            if cred.validate_for_send().is_err() {
                return Ok(None);
            }

            // 设置到 credentials map
            {
                let mut credentials = state.credentials.lock().unwrap();
                credentials.insert(uid_to_activate.clone(), cred.clone());
            }
            {
                let mut credential_state = state.credential.lock().await;
                *credential_state = Some(cred.clone());
            }
            {
                let mut active_id = state.active_account_id.lock().unwrap();
                *active_id = Some(uid_to_activate.clone());
            }

            // 也加载其他非活跃账号到 credentials map
            {
                let mut credentials = state.credentials.lock().unwrap();
                for (uid, cookie_str) in &cookies {
                    if uid == &uid_to_activate {
                        continue;
                    }
                    let mut parsed = BiliCredential::from_cookie_str(cookie_str);
                    ensure_buvid(&mut parsed);
                    if parsed.validate_for_send().is_ok() {
                        credentials.insert(uid.clone(), parsed);
                    }
                }
            }

            cred
    };

    // 验证活跃账号的登录状态是否仍然有效
    // 网络请求失败时（如离线），直接返回缓存的凭据，不清除登录状态
    let api = build_api_client(Some(parsed.clone()), &state);
    let login_status = match api.verify_login_status().await {
        Ok(status) => status,
        Err(_) => {
            // 网络请求失败，返回缓存的凭据
            let mut credential = Credential::mock();
            credential.account_id = parsed.dede_user_id.clone().unwrap_or_default();
            credential.uid = parsed
                .dede_user_id
                .as_deref()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            credential.expires_at = {
                let active_id = state.active_account_id.lock().unwrap();
                let metas = state.account_metas.lock().unwrap();
                active_id.as_deref().and_then(|id| metas.get(id)).and_then(|m| m.expires_at)
            };
            return Ok(Some(credential));
        }
    };

    if !login_status.is_logged_in {
        // 只清除活跃状态，不删除 cookie —— 可能是网络问题导致验证失败
        // 保留凭据让用户下次可以重试或手动切换
        {
            let mut credential_state = state.credential.lock().await;
            *credential_state = None;
        }
        {
            let mut active_id = state.active_account_id.lock().unwrap();
            *active_id = None;
        }
        if let Err(e) = credential_store::clear_active_account_id(&app) { warn!("清除活跃账号 ID 持久化失败: {e}"); }
        let _ = tray::refresh_tray(&app);
        return Ok(None);
    }

    let expires_at = {
        let active_id = state.active_account_id.lock().unwrap();
        let metas = state.account_metas.lock().unwrap();
        active_id.as_deref().and_then(|id| metas.get(id)).and_then(|m| m.expires_at)
    };
    Ok(Some(build_credential_from_login(&login_status, &parsed, expires_at)))
}

/// 停止自动发送 + 断开 WS
async fn stop_auto_and_ws(state: &AppState) {
    {
        let mut auto_sender = state.auto_sender.lock().await;
        if let Some(shutdown_tx) = auto_sender.shutdown_tx.take() {
            let _ = shutdown_tx.send(());
        }
    }
    {
        let mut ws_client = state.ws_client.lock().await;
        if let Some(client) = ws_client.as_mut() {
            client.disconnect().await;
        }
    }
}

/// 停止自动发送 + 断开 WS + 清除活跃凭据（内部辅助函数）
async fn deactivate_current(state: &AppState) {
    stop_auto_and_ws(state).await;

    // 清除活跃凭据
    {
        let mut credential_state = state.credential.lock().await;
        *credential_state = None;
    }
    {
        let mut active = state.active_account_id.lock().unwrap();
        *active = None;
    }

    // 清除发送凭证
    {
        let mut sending = state.sending_credential.lock().await;
        *sending = None;
    }
}

/// 移除指定账号，返回新的活跃账号 ID（如果自动激活了另一个账号）
#[tauri::command]
pub async fn remove_account(
    app: tauri::AppHandle,
    account_id: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let is_active = {
        let active_id = state.active_account_id.lock().unwrap();
        active_id.as_deref() == Some(&account_id)
    };

    if is_active {
        deactivate_current(&state).await;
    } else {
        let mut sending = state.sending_credential.lock().await;
        if sending.as_ref().and_then(|c| c.dede_user_id.as_ref()) == Some(&account_id) {
            *sending = None;
            let _ = app.emit("sending-account-switched", Option::<String>::None);
        }
    }

    if let Err(e) = credential_store::remove_cookie(&app, &account_id) { warn!("移除账号 Cookie 持久化失败: {e}"); }
    if let Err(e) = credential_store::remove_account_meta(&app, &account_id) { warn!("移除账号元数据持久化失败: {e}"); }
    state.credentials.lock().unwrap().remove(&account_id);
    state.account_metas.lock().unwrap().remove(&account_id);

    if is_active {
        if let Err(e) = credential_store::clear_active_account_id(&app) { warn!("清除活跃账号 ID 持久化失败: {e}"); }

        // 如果还有其他账号，自动激活第一个
        let next = {
            let credentials = state.credentials.lock().unwrap();
            credentials.iter().next().map(|(uid, cred)| (uid.clone(), cred.clone()))
        };
        if let Some((next_uid, next_cred)) = next {
            {
                let mut credential_state = state.credential.lock().await;
                *credential_state = Some(next_cred);
            }
            {
                let mut active = state.active_account_id.lock().unwrap();
                *active = Some(next_uid.clone());
            }
            credential_store::save_active_account_id(&app, &next_uid)?;
            let _ = tray::refresh_tray(&app);
            Ok(Some(next_uid))
        } else {
            let _ = tray::refresh_tray(&app);
            Ok(None)
        }
    } else {
        let _ = tray::refresh_tray(&app);
        Ok(None)
    }
}

/// 切换活跃账号
#[tauri::command]
pub async fn switch_account(
    app: tauri::AppHandle,
    account_id: String,
    state: State<'_, AppState>,
) -> Result<Credential, String> {
    // 获取目标账号凭据
    let cred = {
        let credentials = state.credentials.lock().unwrap();
        credentials
            .get(&account_id)
            .cloned()
            .ok_or_else(|| format!("账号 {account_id} 未找到"))?
    };

    stop_auto_and_ws(&state).await;

    // 验证新账号登录状态
    let api = build_api_client(Some(cred.clone()), &state);
    let login_status = api.verify_login_status().await?;

    if !login_status.is_logged_in {
        return Err("该账号登录已过期，请重新登录".to_string());
    }

    // 设置为活跃账号
    {
        let mut credential_state = state.credential.lock().await;
        *credential_state = Some(cred.clone());
    }
    {
        let mut active = state.active_account_id.lock().unwrap();
        *active = Some(account_id.clone());
    }

    // 清理匿名凭据（如果存在）
    {
        let mut credentials = state.credentials.lock().unwrap();
        credentials.remove(ANONYMOUS_ACCOUNT_ID);
    }

    // 清除发送凭证（下次打开弹幕窗口时会 fallback 到新的主凭证）
    {
        let mut sending = state.sending_credential.lock().await;
        *sending = None;
    }

    // 持久化活跃账号
    credential_store::save_active_account_id(&app, &account_id)?;

    // 更新账号元数据（切换后可能需要刷新用户名）
    {
        let existing_expires = state.account_metas.lock().unwrap().get(&account_id).and_then(|m| m.expires_at);
        let meta = credential_store::AccountMeta {
            username: if let Some(ref account) = login_status.account {
                account.username.clone()
            } else {
                format!("账号 {}", cred.dede_user_id.as_deref().unwrap_or(&account_id))
            },
            avatar: login_status.account.as_ref().and_then(|a| a.avatar.clone()),
            expires_at: existing_expires,
        };
        credential_store::save_account_meta(&app, &account_id, &meta)?;
        let mut account_metas = state.account_metas.lock().unwrap();
        account_metas.insert(account_id.clone(), meta);
    }

    let _ = tray::refresh_tray(&app);

    let expires_at = state.account_metas.lock().unwrap().get(&account_id).and_then(|m| m.expires_at);
    let credential = build_credential_from_login(&login_status, &cred, expires_at);
    // 账号页、托盘与 MCP 都会走这里；切换主账号会同时清除发送账号覆盖。
    let _ = app.emit("account-switched", serde_json::json!({
        "accountId": account_id,
        "credential": credential,
    }));
    Ok(credential)
}

/// 获取所有已登录的账号列表
#[tauri::command]
pub async fn list_accounts(state: State<'_, AppState>) -> Result<Vec<Credential>, String> {
    let credentials = state.credentials.lock().unwrap();
    let metas = state.account_metas.lock().unwrap();

    let mut accounts = Vec::new();
    for (uid, cred) in credentials.iter() {
        let uid_num = cred
            .dede_user_id
            .as_deref()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);

        let meta = metas.get(uid);

        accounts.push(Credential {
            account_id: uid.clone(),
            uid: uid_num,
            username: meta.map(|m| m.username.clone()).unwrap_or_else(|| format!("账号 {uid_num}")),
            avatar: meta.and_then(|m| m.avatar.clone()),
            expires_at: meta.and_then(|m| m.expires_at),
        });
    }

    Ok(accounts)
}

/// 切换发送弹幕使用的账号（不断开 WS / 音频流）
#[tauri::command]
pub async fn switch_sending_account(
    app: tauri::AppHandle,
    account_id: String,
    state: State<'_, AppState>,
) -> Result<Credential, String> {
    // 查找目标账号凭据
    let cred = {
        let credentials = state.credentials.lock().unwrap();
        credentials
            .get(&account_id)
            .cloned()
            .ok_or_else(|| format!("账号 {account_id} 未找到"))?
    };

    // 验证登录状态
    let api = build_api_client(Some(cred.clone()), &state);
    let login_status = api.verify_login_status().await?;

    if !login_status.is_logged_in {
        return Err("该账号登录已过期，请重新登录".to_string());
    }

    // 设置发送凭据
    {
        let mut sending = state.sending_credential.lock().await;
        *sending = Some(cred.clone());
        let _ = app.emit("sending-account-switched", &account_id);
    }

    log::info!("已切换发送账号为: {account_id}");

    let expires_at = state.account_metas.lock().unwrap().get(&account_id).and_then(|m| m.expires_at);
    Ok(build_credential_from_login(&login_status, &cred, expires_at))
}

/// 获取当前发送账号 ID（未设置时返回 None）
#[tauri::command]
pub async fn get_sending_account_id(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let sending = state.sending_credential.lock().await;
    Ok(sending.as_ref().and_then(|c| c.dede_user_id.clone()))
}

/// 切换到匿名模式（仅包含 buvid3，可获取弹幕流和音频流）
#[tauri::command]
pub async fn switch_to_anonymous(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Credential, String> {
    stop_auto_and_ws(&state).await;

    // 创建匿名凭据
    let anon_cred = BiliCredential::anonymous();

    // 设置为活跃凭据
    {
        let mut credential_state = state.credential.lock().await;
        *credential_state = Some(anon_cred.clone());
    }
    {
        let mut active = state.active_account_id.lock().unwrap();
        *active = Some(ANONYMOUS_ACCOUNT_ID.to_string());
    }

    // 添加到 credentials map（转移所有权，避免额外克隆）
    {
        let mut credentials = state.credentials.lock().unwrap();
        credentials.insert(ANONYMOUS_ACCOUNT_ID.to_string(), anon_cred);
    }

    // 清除发送凭证
    {
        let mut sending = state.sending_credential.lock().await;
        *sending = None;
    }

    // 注意：匿名模式不持久化 active_account_id，重启后自动恢复到之前的登录账号

    let _ = tray::refresh_tray(&app);

    log::info!("已切换到匿名模式");

    let credential = Credential {
        account_id: ANONYMOUS_ACCOUNT_ID.to_string(),
        uid: 0,
        username: "匿名模式".to_string(),
        avatar: None,
        expires_at: None,
    };

    // 发送跨窗口事件，通知其他窗口更新状态
    let _ = app.emit("account-switched", serde_json::json!({
        "accountId": ANONYMOUS_ACCOUNT_ID,
        "credential": credential,
    }));

    Ok(credential)
}

/// 刷新账号信息（重新验证登录状态，更新用户名和头像）
#[tauri::command]
pub async fn refresh_account_info(
    app: tauri::AppHandle,
    account_id: String,
    state: State<'_, AppState>,
) -> Result<Credential, String> {
    let cred = {
        let credentials = state.credentials.lock().unwrap();
        credentials
            .get(&account_id)
            .cloned()
            .ok_or_else(|| format!("账号 {account_id} 未找到"))?
    };

    let api = build_api_client(Some(cred.clone()), &state);
    let login_status = api.verify_login_status().await?;

    if !login_status.is_logged_in {
        return Err("Cookie 已失效，请重新登录".to_string());
    }

    // 更新元数据
    let existing_expires = state.account_metas.lock().unwrap().get(&account_id).and_then(|m| m.expires_at);
    let meta = credential_store::AccountMeta {
        username: if let Some(ref account) = login_status.account {
            account.username.clone()
        } else {
            format!("账号 {}", account_id)
        },
        avatar: login_status.account.as_ref().and_then(|a| a.avatar.clone()),
        expires_at: existing_expires,
    };
    credential_store::save_account_meta(&app, &account_id, &meta)?;
    {
        let mut account_metas = state.account_metas.lock().unwrap();
        account_metas.insert(account_id.clone(), meta);
    }

    let _ = tray::refresh_tray(&app);

    Ok(build_credential_from_login(&login_status, &cred, existing_expires))
}

/// 刷新 Cookie 授权（通过 TV OAuth refresh_token 续期）
#[tauri::command]
pub async fn refresh_cookie(
    app: tauri::AppHandle,
    account_id: String,
    state: State<'_, AppState>,
) -> Result<Credential, String> {
    // 获取 refresh_token
    let refresh_token = credential_store::load_refresh_token(&app, &account_id)?
        .ok_or_else(|| "该账号没有 refresh_token，无法刷新授权。请重新扫码登录。".to_string())?;

    // 获取 access_token
    let access_token = credential_store::load_access_key(&app, &account_id)?
        .ok_or_else(|| "该账号没有 access_token，无法刷新授权。请重新扫码登录。".to_string())?;

    // 刷新协议由共享内核实现；这里只负责把新凭据写回本地账号。
    let refreshed =
        danmaku_kit::bili::login::refresh_access_token(USER_AGENT, &access_token, &refresh_token)
            .await?;
    let new_access_token = refreshed.access_token;
    let new_refresh_token = refreshed.refresh_token.unwrap_or_default();
    let sessdata_expires = refreshed.expires_at;
    let cookie_str = refreshed.cookie;

    // 用新 cookie 完成登录
    let mut credential = complete_login_with_cookie(&app, &state, cookie_str).await?;
    let uid_str = credential.uid.to_string();

    // 更新 access_key
    {
        let mut credentials = state.credentials.lock().unwrap();
        if let Some(ref mut c) = credentials.get_mut(&uid_str) {
            c.access_key = Some(new_access_token.clone());
        }
    }
    {
        let mut cred = state.credential.lock().await;
        if let Some(ref mut c) = *cred {
            c.access_key = Some(new_access_token.clone());
        }
    }
    let _ = credential_store::save_access_key(&app, &uid_str, &new_access_token);

    // 更新 refresh_token
    if !new_refresh_token.is_empty() {
        let _ = credential_store::save_refresh_token(&app, &uid_str, &new_refresh_token);
    }

    // 更新过期时间
    if let Some(expires) = sessdata_expires {
        if expires > 0 {
            let mut metas = state.account_metas.lock().unwrap();
            if let Some(meta) = metas.get_mut(&uid_str) {
                meta.expires_at = Some(expires);
            }
            let _ = credential_store::save_account_metas(&app, &metas);
            credential.expires_at = Some(expires);
        }
    }

    let _ = tray::refresh_tray(&app);
    log::info!("账号 {account_id} Cookie 授权已刷新");

    Ok(credential)
}
