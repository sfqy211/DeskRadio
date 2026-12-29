#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeSetting {
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimitSetting {
    pub max_per_window: u32,
    pub window_sec: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiskControlSetting {
    pub random_interval: bool,
    pub jitter: bool,
    pub auto_pause_on_mute: bool,
    pub append_random_suffix: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveSetting {
    pub auto_connect: bool,
    pub auto_reconnect: bool,
    pub reconnect_interval: u32,
    pub max_reconnect_interval: u32,
    /// 进入直播间上报（room_entry_action）：观看时长/粉丝团亲密度等统计以此为准
    #[serde(default)]
    pub entry_action: bool,
}

/// 活动栏（进场/点赞）显示模式：hidden / latest / scroll
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivityBarMode {
    Hidden,
    #[default]
    Latest,
    Scroll,
}

impl<'de> serde::Deserialize<'de> for ActivityBarMode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "hidden" => Self::Hidden,
            "scroll" => Self::Scroll,
            // 未知值回退默认，避免单个坏字段导致整份设置加载失败
            _ => Self::default(),
        })
    }
}

impl serde::Serialize for ActivityBarMode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Self::Hidden => "hidden",
            Self::Latest => "latest",
            Self::Scroll => "scroll",
        })
    }
}

/// 活动栏过滤：all / entry / like
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivityFilter {
    #[default]
    All,
    Entry,
    Like,
}

impl<'de> serde::Deserialize<'de> for ActivityFilter {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "entry" => Self::Entry,
            "like" => Self::Like,
            _ => Self::default(),
        })
    }
}

impl serde::Serialize for ActivityFilter {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Self::All => "all",
            Self::Entry => "entry",
            Self::Like => "like",
        })
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSetting {
    pub theme: String,
    /// 界面动效：system 跟随系统「减少动态效果」/ enabled 强制开启 / reduced 强制关闭
    #[serde(default = "default_motion")]
    pub motion: String,
    /// 弹幕窗按位置跟随下方画面的颜色和亮度
    #[serde(default)]
    pub auto_theme_from_background: bool,
    pub font_size: u32,
    pub show_medal: bool,
    /// 徽章视觉预设：classic 官方图标+实心粉丝牌 / light 矢量图标+描边粉丝牌
    #[serde(default = "default_badge_style")]
    pub badge_style: String,
    pub show_level: bool,
    #[serde(default)]
    pub hide_glory_level: bool,
    #[serde(default)]
    pub hide_fan_medal: bool,
    #[serde(default)]
    pub hide_admin_badge: bool,
    #[serde(default)]
    pub hide_user_id_color: bool,
    #[serde(default)]
    pub hide_username: bool,
    #[serde(default)]
    pub hide_contribution_rank: bool,
    /// 关闭后不渲染 B 站「气泡」聊天皮肤的半透明渐变背景
    #[serde(default)]
    pub hide_bubble_color: bool,
    #[serde(default = "default_opacity")]
    pub opacity: u32,
    /// 表情显示样式：hidden / text / image
    #[serde(default = "default_emoticon_style")]
    pub emoticon_style: String,
    /// 弹幕正文行内表情图片相对字号的高度百分比（100 = 与文字等高）
    #[serde(default = "default_emoticon_size")]
    pub emoticon_size: u32,
    /// 活动栏（进场/点赞）显示模式：hidden / latest / scroll
    #[serde(default)]
    pub activity_bar_mode: ActivityBarMode,
    /// 活动栏过滤：all / entry / like
    #[serde(default)]
    pub activity_filter: ActivityFilter,
    /// 右上角信息栏各项的合并/单独显示：true = 合并进弹出面板，false = 单独显示在栏上
    #[serde(default)]
    pub status_bar_merged: StatusBarMerged,
    /// 关闭后 SC/礼物/舰长与普通弹幕一致：无价格胶囊与着色，只保留纯文字
    #[serde(default)]
    pub plain_price_messages: bool,
    /// 金额档位配色，缺项按档回退内置默认色
    #[serde(default)]
    pub price_colors: PriceColors,
    /// 侧边吸附收起/展开动画时长（毫秒），0 为关闭动画
    #[serde(default = "default_dock_anim_ms")]
    pub dock_anim_ms: u32,
    /// 自定义主题色（亮色模式 hex，空 = 默认石墨）
    #[serde(default)]
    pub theme_accent_light: String,
    /// 自定义主题色（暗色模式 hex，空 = 默认石墨）
    #[serde(default)]
    pub theme_accent_dark: String,
    /// 弹幕窗口标题栏各按钮的显隐（默认全部显示）
    #[serde(default)]
    pub title_bar_buttons: TitleBarButtons,
    /// 弹幕窗口外观（强调色 / 功能栏展开状态 / 收起条）
    #[serde(default)]
    pub danmaku_window: DanmakuWindowStyle,
}

/// 右上角信息栏各项的合并/单独显示配置（true = 合并到弹出面板，false = 单独显示）。
/// 默认除在线人数与营收总数单独显示外，其余全部合并。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StatusBarMerged {
    pub danmaku_count: bool,
    pub gift_total: bool,
    pub super_chat_count: bool,
    pub guard_count: bool,
    pub live_duration: bool,
    pub online_count: bool,
    pub watched_count: bool,
    pub total_like_count: bool,
}

impl Default for StatusBarMerged {
    fn default() -> Self {
        Self {
            danmaku_count: true,
            gift_total: false,
            super_chat_count: true,
            guard_count: true,
            live_duration: true,
            online_count: false,
            watched_count: true,
            total_like_count: true,
        }
    }
}

/// 金额档位配色：醒目留言与礼物共用金额六档，大航海按等级单独配色。
/// 所有字段都带 serde 默认值——旧持久化数据没有这个对象时整体取默认，
/// 局部缺字段时只回退该档，不会把整份设置读失败。
///
/// 早期版本有一档独立 `gift` 色（已删除）。旧库里残留的该键会被 serde 忽略
/// （本结构未启用 `deny_unknown_fields`），读取不受影响。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PriceColors {
    /// 醒目留言与礼物 ≤30 元
    pub sc_tier1: String,
    /// 醒目留言与礼物 31–50 元
    pub sc_tier2: String,
    /// 醒目留言与礼物 51–100 元
    pub sc_tier3: String,
    /// 醒目留言与礼物 101–500 元
    pub sc_tier4: String,
    /// 醒目留言与礼物 501–1000 元
    pub sc_tier5: String,
    /// 醒目留言与礼物 >1000 元
    pub sc_tier6: String,
    /// 总督
    pub guard_governor: String,
    /// 提督
    pub guard_admiral: String,
    /// 舰长
    pub guard_captain: String,
}

impl Default for PriceColors {
    fn default() -> Self {
        Self {
            sc_tier1: "#2A60B2".into(),
            sc_tier2: "#427D9A".into(),
            sc_tier3: "#E0913F".into(),
            sc_tier4: "#D4464A".into(),
            sc_tier5: "#9C3D9C".into(),
            sc_tier6: "#B01F1F".into(),
            guard_governor: "#F77102".into(),
            guard_admiral: "#AA3CDD".into(),
            guard_captain: "#006FE6".into(),
        }
    }
}

/// 弹幕窗口外观设置
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DanmakuWindowStyle {
    /// 强调色模式：follow 跟随全局主题 / custom 独立色
    #[serde(default = "default_accent_mode")]
    pub accent_mode: String,
    /// 独立强调色 hex（accent_mode = custom 时生效）
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    /// 功能栏是否展开：默认收起，由弹幕窗内按钮切换后持久化
    #[serde(default)]
    pub function_bar_expanded: bool,
    /// 收起条开关：关闭后收缩态不绘制任何可见内容（鼠标命中区仍在）
    #[serde(default = "default_true")]
    pub dock_enabled: bool,
    /// 收起条中央提示线（样式与尺寸固定，仅此项可配）
    #[serde(default = "default_true")]
    pub dock_indicator: bool,
}

fn default_accent_mode() -> String {
    "follow".into()
}
fn default_accent_color() -> String {
    "#E11D48".into()
}
impl Default for DanmakuWindowStyle {
    fn default() -> Self {
        Self {
            accent_mode: default_accent_mode(),
            accent_color: default_accent_color(),
            function_bar_expanded: false,
            dock_enabled: true,
            dock_indicator: true,
        }
    }
}

fn default_true() -> bool {
    true
}

/// 弹幕窗口标题栏按钮显隐设置：false = 从标题栏移除该按钮。
/// 字段级 serde 默认保证旧数据（无此对象或缺字段）升级后按钮不消失。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleBarButtons {
    /// 置顶
    #[serde(default = "default_true")]
    pub pin: bool,
    /// 锁定位置
    #[serde(default = "default_true")]
    pub lock: bool,
    /// 仅输入框模式
    #[serde(default = "default_true")]
    pub input_only: bool,
    /// 窗口透传
    #[serde(default = "default_true")]
    pub passthrough: bool,
    /// 隐身（鼠标离开自动隐藏）
    #[serde(default = "default_true")]
    pub stealth: bool,
    /// 隐藏到托盘（关闭按钮）
    #[serde(default = "default_true")]
    pub close: bool,
    /// 房间切换胶囊
    #[serde(default = "default_true")]
    pub room_switcher: bool,
}

impl Default for TitleBarButtons {
    fn default() -> Self {
        Self {
            pin: true,
            lock: true,
            input_only: true,
            passthrough: true,
            stealth: true,
            close: true,
            room_switcher: true,
        }
    }
}

fn default_dock_anim_ms() -> u32 {
    220
}

fn default_opacity() -> u32 {
    90
}

fn default_emoticon_style() -> String {
    "image".into()
}

fn default_emoticon_size() -> u32 {
    150
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSetting {
    pub mute_alert: bool,
    pub cookie_expiry: bool,
    pub send_success: bool,
    pub sc_alert: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSetting {
    /// 默认音量百分比 (0~100)
    pub default_volume: u32,
    /// 直播音频静音状态
    #[serde(default)]
    pub muted: bool,
    /// 进入直播间时自动播放音频
    pub auto_play: bool,
    /// 音频输出设备（WebView2 的 deviceId）；空字符串 = 跟随系统默认设备
    #[serde(default)]
    pub output_device_id: String,
    /// 当前使用的输出设备被拔出时的处理：
    /// continue = 回退到系统默认设备继续播放；disconnect = 停止播放并断开音频流
    #[serde(default = "default_output_device_lost_action")]
    pub output_device_lost_action: String,
}

fn default_output_device_lost_action() -> String {
    "continue".into()
}

impl Default for AudioSetting {
    fn default() -> Self {
        Self {
            default_volume: 80,
            muted: false,
            auto_play: false,
            output_device_id: String::new(),
            output_device_lost_action: default_output_device_lost_action(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ListenSetting {
    pub auto_next: bool,
    pub subtitle_font_size: u32,
    pub subtitle_auto_follow: bool,
    pub subtitle_show_time: bool,
}

impl Default for ListenSetting {
    fn default() -> Self {
        Self {
            auto_next: true,
            subtitle_font_size: 16,
            subtitle_auto_follow: true,
            subtitle_show_time: false,
        }
    }
}

fn default_sc_toggle_window() -> Option<String> {
    Some("Ctrl+Alt+D".into())
}

fn default_sc_toggle_input_only() -> Option<String> {
    // 对齐参考项目 live-moyu 的悬浮输入框唤起键
    Some("Ctrl+Alt+B".into())
}

fn default_sc_zoom_in() -> Option<String> {
    Some("Ctrl+=".into())
}

fn default_sc_zoom_out() -> Option<String> {
    Some("Ctrl+-".into())
}

fn default_sc_zoom_reset() -> Option<String> {
    Some("Ctrl+0".into())
}

/// 快捷键绑定：全局动作经 global-shortcut 插件注册（None = 未绑定），
/// 界面缩放三键在应用内解析（Rust 侧仅存储，不注册）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutsSetting {
    /// 显示/隐藏应用窗口（与托盘左键同语义）
    #[serde(default = "default_sc_toggle_window")]
    pub toggle_window: Option<String>,
    /// 弹幕窗进入/退出仅输入框模式
    #[serde(default = "default_sc_toggle_input_only")]
    pub toggle_input_only: Option<String>,
    /// 直播音频播放/暂停
    #[serde(default)]
    pub toggle_audio: Option<String>,
    /// 直播音频静音切换
    #[serde(default)]
    pub toggle_mute: Option<String>,
    /// 界面放大（应用内）
    #[serde(default = "default_sc_zoom_in")]
    pub ui_zoom_in: Option<String>,
    /// 界面缩小（应用内）
    #[serde(default = "default_sc_zoom_out")]
    pub ui_zoom_out: Option<String>,
    /// 界面缩放重置（应用内）
    #[serde(default = "default_sc_zoom_reset")]
    pub ui_zoom_reset: Option<String>,
}

impl Default for ShortcutsSetting {
    fn default() -> Self {
        Self {
            toggle_window: default_sc_toggle_window(),
            toggle_input_only: default_sc_toggle_input_only(),
            toggle_audio: None,
            toggle_mute: None,
            ui_zoom_in: default_sc_zoom_in(),
            ui_zoom_out: default_sc_zoom_out(),
            ui_zoom_reset: default_sc_zoom_reset(),
        }
    }
}

pub const STT_LITE_ID: &str = "sherpa-onnx-streaming-zipformer-small-ctc-zh-int8-2025-04-01";
pub const FUNASR_NANO_ID: &str = "sherpa-onnx-sense-voice-funasr-nano-int8-2025-12-17";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SttSetting {
    pub enabled: bool,
    /// 已安装的识别模型子目录名。
    pub model_id: String,
    /// 各直播间共用的 X-ASR 自定义中文热词。
    #[serde(default)]
    pub x_asr_hotwords: Vec<String>,
    /// Sync delay in ms (-2000 ~ +2000)
    pub sync_delay_ms: i32,
    /// 自定义模型目录（None/空 = 默认 {app_data_dir}/models/stt）
    #[serde(default)]
    pub custom_model_dir: Option<String>,
}

impl Default for SttSetting {
    fn default() -> Self {
        Self {
            enabled: false,
            model_id: FUNASR_NANO_ID.to_string(),
            x_asr_hotwords: Vec::new(),
            sync_delay_ms: 0,
            custom_model_dir: None,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheSetting {
    /// 三栏（弹幕/礼物/动态消息）共用的消息缓存上限，0 表示无限制。
    /// alias 兼容旧版单弹幕上限字段：旧持久化数据无需迁移即可读取。
    #[serde(default = "default_message_limit", alias = "danmakuLimit")]
    pub message_limit: u32,
}

impl Default for CacheSetting {
    fn default() -> Self {
        Self {
            message_limit: default_message_limit(),
        }
    }
}

fn default_message_limit() -> u32 {
    200
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedUser {
    pub uid: u64,
    pub username: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterSetting {
    pub blocked_users: Vec<BlockedUser>,
    pub blocked_keywords: Vec<String>,
}

impl Default for FilterSetting {
    fn default() -> Self {
        Self {
            blocked_users: Vec::new(),
            blocked_keywords: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VisualProfile {
    pub accent: String,
    /// 页面主背景（卡片外围的底色）
    pub background: String,
    /// 卡片/面板底色。留空时由 background 自动推导
    pub card: String,
    pub foreground: String,
    pub font_family: String,
    pub content_font_family: String,
}

impl Default for VisualProfile {
    fn default() -> Self {
        Self {
            accent: String::new(),
            background: String::new(),
            card: String::new(),
            foreground: String::new(),
            font_family: "system".into(),
            content_font_family: "inherit".into(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VisualSetting {
    pub light: VisualProfile,
    pub dark: VisualProfile,
    pub ui_font_size: u32,
    pub content_font_size: u32,
    pub contrast: u32,
}

impl Default for VisualSetting {
    fn default() -> Self {
        Self {
            light: VisualProfile::default(),
            dark: VisualProfile::default(),
            ui_font_size: 14,
            content_font_size: 14,
            contrast: 40,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default, deserialize_with = "crate::locale::deserialize_setting")]
    pub locale: crate::locale::Locale,
    #[serde(default)]
    pub visual: VisualSetting,
    pub send_interval: RangeSetting,
    pub rate_limit: RateLimitSetting,
    pub risk_control: RiskControlSetting,
    pub receive: ReceiveSetting,
    pub appearance: AppearanceSetting,
    pub notification: NotificationSetting,
    #[serde(default)]
    pub cache: CacheSetting,
    #[serde(default)]
    pub audio: AudioSetting,
    #[serde(default)]
    pub listen: ListenSetting,
    #[serde(default)]
    pub stt: SttSetting,
    #[serde(default)]
    pub filter: FilterSetting,
    /// 全局与应用内快捷键绑定
    #[serde(default)]
    pub shortcuts: ShortcutsSetting,
    /// 关闭主窗口行为：ask（每次询问）/ hide（隐藏到托盘）/ exit（退出程序）
    #[serde(default = "default_close_behavior")]
    pub close_behavior: String,
    /// 静默启动：启动时不显示主页面，只在系统托盘常驻
    #[serde(default)]
    pub silent_start: bool,
    /// 启动时显示的窗口：danmaku（弹幕窗口，优先级低于静默启动）/ main（主页面）
    #[serde(default = "default_startup_view")]
    pub startup_view: String,
    /// 在直播间列表、添加主播、账号与视频评论中展示头像
    #[serde(default)]
    pub show_avatars: bool,
}

fn default_close_behavior() -> String {
    "ask".into()
}

fn default_badge_style() -> String {
    "light".into()
}

fn default_motion() -> String {
    "system".into()
}

fn default_startup_view() -> String {
    "danmaku".into()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            locale: crate::locale::Locale::default(),
            visual: VisualSetting::default(),
            send_interval: RangeSetting { min: 1.5, max: 3.0 },
            rate_limit: RateLimitSetting {
                max_per_window: 20,
                window_sec: 30,
            },
            risk_control: RiskControlSetting {
                random_interval: true,
                jitter: true,
                auto_pause_on_mute: true,
                append_random_suffix: false,
            },
            receive: ReceiveSetting {
                auto_connect: true,
                auto_reconnect: true,
                reconnect_interval: 5,
                max_reconnect_interval: 60,
                entry_action: false,
            },
            appearance: AppearanceSetting {
                theme: "system".into(),
                motion: default_motion(),
                auto_theme_from_background: false,
                font_size: 14,
                show_medal: true,
                badge_style: default_badge_style(),
                show_level: true,
                hide_glory_level: false,
                hide_fan_medal: false,
                hide_admin_badge: false,
                hide_user_id_color: false,
                hide_username: false,
                hide_contribution_rank: false,
                hide_bubble_color: false,
                opacity: 90,
                emoticon_style: default_emoticon_style(),
                emoticon_size: default_emoticon_size(),
                activity_bar_mode: ActivityBarMode::default(),
                activity_filter: ActivityFilter::default(),
                status_bar_merged: StatusBarMerged::default(),
                plain_price_messages: false,
                price_colors: PriceColors::default(),
                dock_anim_ms: default_dock_anim_ms(),
                theme_accent_light: String::new(),
                theme_accent_dark: String::new(),
                title_bar_buttons: TitleBarButtons::default(),
                danmaku_window: DanmakuWindowStyle::default(),
            },
            notification: NotificationSetting {
                mute_alert: true,
                cookie_expiry: true,
                send_success: false,
                sc_alert: false,
            },
            cache: CacheSetting::default(),
            audio: AudioSetting::default(),
            listen: ListenSetting::default(),
            stt: SttSetting::default(),
            filter: FilterSetting::default(),
            shortcuts: ShortcutsSetting::default(),
            close_behavior: default_close_behavior(),
            silent_start: false,
            startup_view: default_startup_view(),
            show_avatars: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_stt_settings_keep_the_current_model_without_custom_hotwords() {
        let mut value = serde_json::json!({
            "enabled": true, "modelId": "old-model", "syncDelayMs": 100
        });
        let old: SttSetting = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(old.model_id, "old-model");
        assert!(old.x_asr_hotwords.is_empty());
        value["xAsrHotwords"] = serde_json::json!(["铃鹿卷卷"]);
        let new: SttSetting = serde_json::from_value(value).unwrap();
        assert_eq!(new.x_asr_hotwords, ["铃鹿卷卷"]);
    }

    #[test]
    fn old_price_colors_with_legacy_gift_key_still_load() {
        // 回归：早期版本有一档独立的 `gift` 色，现已并入金额档位。
        // 旧库里残留该键时必须能正常反序列化（serde 会忽略未知字段），
        // 否则老用户升级后设置页直接读失败。
        // 注意用 r##"..."##：JSON 里的 "#111111" 会被 r#"..."# 的 "# 提前闭合
        let raw = r##"{
            "scTier1": "#111111", "scTier2": "#222222", "scTier3": "#333333",
            "scTier4": "#444444", "scTier5": "#555555", "scTier6": "#666666",
            "gift": "#B45309",
            "guardGovernor": "#777777", "guardAdmiral": "#888888", "guardCaptain": "#999999"
        }"##;
        let colors: PriceColors = serde_json::from_str(raw).expect("旧数据应能读取");
        assert_eq!(colors.sc_tier1, "#111111");
        assert_eq!(colors.guard_captain, "#999999");
    }

    #[test]
    fn price_colors_round_trip_has_no_gift_key() {
        // 新结构序列化后不应再写出已废弃的 gift 键
        let json = serde_json::to_value(PriceColors::default()).unwrap();
        assert!(json.get("gift").is_none(), "gift 键应已移除");
        for key in ["scTier1", "scTier6", "guardGovernor", "guardAdmiral", "guardCaptain"] {
            assert!(json.get(key).is_some(), "{key} 缺失");
        }
    }

    #[test]
    fn function_bar_expanded_defaults_collapsed_and_round_trips() {
        // 旧设置里的 functionBar 形态字段已被忽略，升级后默认收起功能栏
        let legacy = serde_json::json!({ "functionBar": "pinned" });
        let style: DanmakuWindowStyle = serde_json::from_value(legacy).unwrap();
        assert!(!style.function_bar_expanded);

        let expanded: DanmakuWindowStyle =
            serde_json::from_value(serde_json::json!({ "functionBarExpanded": true })).unwrap();
        assert!(expanded.function_bar_expanded);
        let saved = serde_json::to_value(&expanded).unwrap();
        assert_eq!(saved.get("functionBarExpanded"), Some(&serde_json::json!(true)));
        assert!(saved.get("functionBar").is_none());
    }

    #[test]
    fn audio_setting_muted_defaults_false_and_round_trips() {
        let legacy = serde_json::json!({
            "defaultVolume": 65,
            "autoPlay": true
        });
        let parsed: AudioSetting = serde_json::from_value(legacy).unwrap();
        assert_eq!(parsed.default_volume, 65);
        assert!(parsed.auto_play);
        assert!(!parsed.muted);

        let muted_setting = AudioSetting {
            muted: true,
            ..parsed
        };
        let serialized = serde_json::to_value(&muted_setting).unwrap();
        assert_eq!(serialized.get("muted"), Some(&serde_json::json!(true)));
        let round_tripped: AudioSetting = serde_json::from_value(serialized).unwrap();
        assert!(round_tripped.muted);
    }
}
