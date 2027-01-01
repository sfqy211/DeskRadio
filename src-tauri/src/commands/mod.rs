use crate::bili::api::BiliApiClient;
use crate::bili::credential::BiliCredential;
use crate::AppState;
use tauri::State;

pub mod audio;
pub mod auth;
pub mod danmaku;
pub mod download;
pub mod gift;
pub mod live_frame;
pub mod log;
pub mod message_template;
pub mod proxy;
pub mod room;
pub mod selections;
pub mod settings;
pub mod stt;
pub mod stt_download;
pub mod update;
pub mod video;
pub mod video_stt;
pub mod video_window;
pub mod websocket;

pub fn build_api_client(
    credential: Option<BiliCredential>,
    state: &State<'_, AppState>,
) -> BiliApiClient {
    BiliApiClient::new(
        state.proxy_client.clone(),
        credential,
        state.wbi_cache.clone(),
    )
}

/// 获取发送凭证：优先 sending_credential，fallback 到主 credential
pub async fn get_sending_credential(state: &AppState) -> Option<BiliCredential> {
    let sending = state.sending_credential.lock().await;
    if sending.is_some() {
        return sending.clone();
    }
    state.credential.lock().await.clone()
}

/// 未知身份不能共用空字符串缓存，也不能借用请求参数替代实际发送账号。
fn checked_sender_id(
    credential: Option<&BiliCredential>,
    expected: Option<&str>,
) -> Result<Option<String>, String> {
    let sender = credential
        .and_then(|c| c.dede_user_id.as_deref())
        .filter(|id| !id.is_empty());
    if let Some(id) = expected.filter(|id| !id.is_empty()) {
        if Some(id) != sender {
            return Err("发送账号已切换，请重新打开表情面板".to_string());
        }
    }
    Ok(sender.map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sender_snapshot_is_authoritative_for_ui_and_mcp() {
        let sender = BiliCredential {
            dede_user_id: Some("42".into()),
            ..Default::default()
        };
        assert_eq!(
            checked_sender_id(Some(&sender), None).unwrap().as_deref(),
            Some("42")
        );
        assert_eq!(
            checked_sender_id(Some(&sender), Some("42"))
                .unwrap()
                .as_deref(),
            Some("42")
        );
        assert!(checked_sender_id(Some(&sender), Some("7")).is_err());
        assert!(checked_sender_id(None, Some("42")).is_err());
        assert!(checked_sender_id(None, None).unwrap().is_none());
    }
}
