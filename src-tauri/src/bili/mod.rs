//! 保留客户端原有模块路径，实现在共享核心 `danmaku-kit` 中维护。
//!
//! `mock` 与 `ws_client` 属于客户端形态（调试设施与窗口事件分发），仍留在本地。

pub mod api;
pub mod buvid;
pub mod credential;
pub mod heartbeat;
pub mod mock;
pub mod protocol;
pub mod room_sample;

pub mod wbi;
pub mod ws_client;

pub use danmaku_kit::bili::{
    sign_params_sorted, unix_secs, APPKEY, APPSECRET, BILI_REFERER,
};
