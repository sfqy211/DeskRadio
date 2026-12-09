//! 弹幕小窗几何（位置 + 尺寸）持久化：在 Rust 侧统一保存/恢复，取代早期前端 localStorage 方案。
//! 直播弹幕窗与视频弹幕窗共用同一份记录（同一「弹幕小窗」的两种内容形态），
//! 输入模式等运行时标志仍按窗口各自读取。
//!
//! 单位口径：
//! - 尺寸持久化为逻辑像素。物理像素只存在于事件与外框查询的瞬间，落盘前换算
//!   （outer_size / scale_factor），恢复时经 inner_size（逻辑）应用，与窗口创建、
//!   吸附约束的单位语义一致。旧方案「时大时小」的根因即单位错配：前端 onResized
//!   存物理像素，创建按逻辑像素解释，DPI≠100% 时每次重开按缩放复利放大。
//! - 位置持久化为物理像素。全局坐标属于虚拟屏幕坐标系，天然以物理像素为准，
//!   除以单块显示器的缩放系数没有全局意义（跨屏即错位），故 x/y 不做缩放换算，
//!   恢复时以 set_position(Physical) 原样应用。恢复前校验坐标仍落在某块显示器内，
//!   显示器配置变化（拔线/改布局）导致坐标失效时回退系统默认定位。
//!
//! 保存时机：全局 on_window_event 的 Resized/Moved 事件，防抖后取停稳几何；
//! 吸附各态（细条/展开预览）的几何不是用户摆放结果，改存 DockState 记录的吸附前几何；
//! 窗口销毁前补存防抖期间的变动，程序退出时限制数据库等待时间。
//! 越界尺寸（瞬态占位/销毁瞬间的异常几何）不落盘；尺寸恢复时整对校验，
//! 仅输入框模式下额外做一次「拖出屏幕就夹回来」的兜底（见 schedule_clamp_into_work_area）。
//! 任一维越界整组弃用，杜绝「宽回退默认、高保留脏值」的细长条。

use crate::{
    commands::{room::DANMAKU_WINDOW_LABEL, video_window},
    selections_store, window_dock, AppState,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};

/// 弹幕窗口正常尺寸约束（逻辑像素）：创建窗口、吸附约束、持久化校验共用同一来源
pub const DANMAKU_MIN_W: f64 = 240.0;
pub const DANMAKU_MIN_H: f64 = 160.0;
pub const DANMAKU_MAX_W: f64 = 1200.0;
pub const DANMAKU_MAX_H: f64 = 900.0;

/// 「仅输入框」紧凑模式约束（逻辑像素）：高度锁定为输入栏一行，宽度可调
pub const INPUT_ONLY_H: f64 = 48.0;
pub const INPUT_ONLY_MIN_W: f64 = 240.0;
pub const INPUT_ONLY_MAX_W: f64 = 520.0;
/// 无保存值时紧凑模式默认宽
pub const INPUT_ONLY_DEFAULT_W: f64 = 360.0;
/// 「仅输入框」表情面板临时尺寸（逻辑像素）：展开时窗口从输入栏位置向上变形
pub const INPUT_ONLY_EMOTE_W: f64 = 360.0;
pub const INPUT_ONLY_EMOTE_H: f64 = 400.0;

/// 视频弹幕窗正常态默认尺寸（逻辑像素）：无保存值时使用（内容比直播窗高：双时间线+底栏）
pub const VIDEO_DEFAULT_W: f64 = 440.0;
pub const VIDEO_DEFAULT_H: f64 = 680.0;

/// 几何在 app_metadata 表中的键：直播弹幕窗与视频弹幕窗共用同一份——
/// 两个小窗是同一「弹幕小窗」的两种内容形态，大小/位置/紧凑模式互相同步，
/// 谁后落盘谁生效（读-改-写保留另一模式的尺寸字段）。
const GEOMETRY_KEY: &str = "danmaku_window_geometry";
/// Resized/Moved 事件防抖：拖拽/DPI 切换/吸附动画期间事件密集，只认停稳后的最后一次
const DEBOUNCE_MS: u64 = 300;
const EXIT_GEOMETRY_BUSY_TIMEOUT: Duration = Duration::from_millis(100);

/// 参与几何持久化的弹幕小窗；未知窗口不落盘
fn geometry_key(label: &str) -> Option<&'static str> {
    match label {
        DANMAKU_WINDOW_LABEL | video_window::LABEL => Some(GEOMETRY_KEY),
        _ => None,
    }
}

/// 是否参与几何持久化（lib.rs 全局事件分流用）
pub fn is_persisted_window(label: &str) -> bool {
    geometry_key(label).is_some()
}

/// 查询某弹幕小窗是否处于「仅输入框」紧凑模式（落盘分流与吸附轮询共用）。
/// 该形态只在直播弹幕窗存在；视频弹幕窗恒为完整模式。
pub fn input_only_active(state: &AppState, label: &str) -> bool {
    label == DANMAKU_WINDOW_LABEL && state.danmaku_input_only.load(Ordering::Relaxed)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct SavedGeometry {
    /// 物理像素全局坐标
    #[serde(default)]
    position: Option<(i32, i32)>,
    /// 完整模式的宽高（逻辑像素）；旧数据必填，新数据按模式只写对应一侧
    #[serde(default)]
    width: Option<f64>,
    #[serde(default)]
    height: Option<f64>,
    /// 当前是否「仅输入框」紧凑模式
    #[serde(default)]
    input_only: bool,
    /// 紧凑模式的宽度（逻辑像素），高度恒为 INPUT_ONLY_H
    #[serde(default)]
    input_only_width: Option<f64>,
}

/// 已保存几何的恢复视图。位置为 None 表示无保存值或坐标已不在任何显示器内，
/// 调用方回退系统默认定位；尺寸为 None 同理回退默认尺寸。
pub struct RestoredGeometry {
    pub size: Option<(f64, f64)>,
    pub position: Option<(i32, i32)>,
    /// 是否「仅输入框」紧凑模式
    pub input_only: bool,
    /// 紧凑模式尺寸（宽已过约束校验，高恒为 INPUT_ONLY_H）；非紧凑模式为 None
    pub input_only_size: Option<(f64, f64)>,
}

/// 各窗口的防抖序号（label -> seq）：每次几何事件递增，落盘任务醒来时序号已被超越
/// 则说明有更新事件接棒。按窗口分桶——两个弹幕小窗的几何变化互不挤掉对方的落盘。
static GEOMETRY_SEQ: std::sync::LazyLock<Mutex<HashMap<String, u64>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// Resized/Moved 事件入口（lib.rs 全局 on_window_event 调用，仅弹幕小窗）。
pub fn on_geometry_changed(app: &AppHandle, label: &str) {
    let seq = {
        let mut seqs = GEOMETRY_SEQ.lock().unwrap_or_else(|e| e.into_inner());
        let entry = seqs.entry(label.to_string()).or_insert(0);
        *entry += 1;
        *entry
    };
    let app = app.clone();
    let label = label.to_string();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(DEBOUNCE_MS)).await;
        let latest = {
            let seqs = GEOMETRY_SEQ.lock().unwrap_or_else(|e| e.into_inner());
            seqs.get(&label).copied().unwrap_or(0)
        };
        if latest == seq {
            save_now(&app, &label);
        }
    });
}

/// 同步落盘当前正常几何。退出房间或关闭视频弹幕窗时，在 destroy 前调用，
/// 兜底「调整后 300ms 内就退出」导致防抖任务来不及写库的情况。
pub fn save_now(app: &AppHandle, label: &str) {
    save_normal_geometry(app, label, false);
}

/// 退出时只补存当前弹幕窗。若其它任务占用数据库，保留上次已保存的几何。
pub fn save_before_app_exit(app: &AppHandle) {
    let label = if app.get_webview_window(DANMAKU_WINDOW_LABEL).is_some() {
        DANMAKU_WINDOW_LABEL
    } else {
        video_window::LABEL
    };
    save_normal_geometry(app, label, true);
}

/// 读取保存的几何。尺寸整对校验：任一维越界即整组弃用（回退默认尺寸），
/// 杜绝单维度回退拼出细长条；位置独立校验（见 position_on_screen）。
/// 未知窗口返回空视图（调用方回退各自默认值）。
pub fn load_geometry(app: &AppHandle, label: &str) -> RestoredGeometry {
    let mut restored = RestoredGeometry {
        size: None,
        position: None,
        input_only: false,
        input_only_size: None,
    };
    let Some(key) = geometry_key(label) else {
        return restored;
    };
    let state = app.state::<AppState>();
    let saved = selections_store::load_values(state.inner(), &[key.to_string()])
        .ok()
        .and_then(|values| values.get(key).cloned())
        .and_then(|value| serde_json::from_value::<SavedGeometry>(value).ok());
    if let Some(saved) = saved {
        log::info!("弹幕小窗几何恢复 [{label}]: {saved:?}");
        // 尺寸整对校验：任一维越界即整组弃用（回退默认尺寸），杜绝单维度回退拼出细长条
        if let (Some(width), Some(height)) = (saved.width, saved.height) {
            if size_in_constraints(width, height) {
                restored.size = Some((width, height));
            } else {
                log::warn!(
                    "弹幕窗口保存尺寸越界，已弃用: {}x{}",
                    width,
                    height
                );
            }
        }
        restored.input_only = saved.input_only;
        if let Some(width) = saved.input_only_width {
            if (INPUT_ONLY_MIN_W..=INPUT_ONLY_MAX_W).contains(&width) {
                restored.input_only_size = Some((width, INPUT_ONLY_H));
            } else {
                log::warn!("弹幕窗口紧凑宽度越界，已弃用: {width}");
            }
        }
        restored.position = saved.position;
    }
    restored
}

/// 校验物理坐标是否落在某块显示器内（恢复前防御显示器配置变化）。
pub fn position_on_screen(window: &WebviewWindow, x: i32, y: i32) -> bool {
    for monitor in window.available_monitors().unwrap_or_default() {
        let mp = monitor.position();
        let ms = monitor.size();
        if x >= mp.x && x < mp.x + ms.width as i32 && y >= mp.y && y < mp.y + ms.height as i32 {
            return true;
        }
    }
    false
}

fn size_in_constraints(width: f64, height: f64) -> bool {
    (DANMAKU_MIN_W..=DANMAKU_MAX_W).contains(&width)
        && (DANMAKU_MIN_H..=DANMAKU_MAX_H).contains(&height)
}

/// 保存弹幕小窗几何：按窗口的当前模式分流——完整模式存位置+宽高，
/// 仅输入框存位置+紧凑宽（读-改-写保留另一模式的尺寸字段）。
/// 吸附态的几何不是用户摆放结果，仍由 window_dock::normal_geometry 提供吸附前值。
fn save_normal_geometry(app: &AppHandle, label: &str, exiting: bool) {
    let Some(key) = geometry_key(label) else {
        return;
    };
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let state = app.state::<AppState>();
    // 表情面板展开中的几何是临时形态，不落盘（仅直播弹幕窗有该形态）
    if label == DANMAKU_WINDOW_LABEL
        && state
            .danmaku_emote_panel
            .load(Ordering::Relaxed)
    {
        return;
    }
    let input_only = input_only_active(state.inner(), label);
    let Some((pos, physical)) = window_dock::normal_geometry(&window, app) else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let width = (physical.width as f64 / scale).round();
    let height = (physical.height as f64 / scale).round();

    let valid_size = if input_only {
        (INPUT_ONLY_MIN_W..=INPUT_ONLY_MAX_W).contains(&width)
    } else {
        size_in_constraints(width, height)
    };
    if !valid_size {
        return;
    }

    let save = |connection: &Connection| {
        // 锁内读改写，保留另一模式的尺寸，避免防抖和退出时相互覆盖。
        let previous: Option<String> = connection
            .query_row("SELECT value FROM app_metadata WHERE key = ?1", [key], |row| row.get(0))
            .optional()
            .map_err(|error| error.to_string())?;
        let previous = previous.and_then(|value| serde_json::from_str::<SavedGeometry>(&value).ok());
        let mut saved = previous.unwrap_or(SavedGeometry {
            position: None,
            width: None,
            height: None,
            input_only: false,
            input_only_width: None,
        });
        saved.position = Some((pos.x, pos.y));
        saved.input_only = input_only;
        if input_only {
            saved.input_only_width = Some(width);
        } else {
            saved.width = Some(width);
            saved.height = Some(height);
        }
        if previous == Some(saved) {
            return Ok(None);
        }
        let value = serde_json::to_string(&saved).map_err(|error| error.to_string())?;
        connection
            .execute(
                "INSERT INTO app_metadata (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|error| error.to_string())?;
        Ok(Some(saved))
    };
    let result = if exiting {
        try_save_on_exit(state.inner(), save)
    } else {
        crate::db::with_connection(state.inner(), save)
    };
    match result {
        Ok(Some(saved)) => log::info!("弹幕小窗几何已落盘 [{label}]: {saved:?}"),
        Ok(None) => {}
        Err(error) => log::warn!("保存弹幕小窗几何失败 [{label}]: {error}"),
    }
}

fn try_save_on_exit(
    state: &AppState,
    save: impl FnOnce(&Connection) -> Result<Option<SavedGeometry>, String>,
) -> Result<Option<SavedGeometry>, String> {
    let guard = state.db.try_lock().map_err(|_| "退出时 SQLite 连接不可用")?;
    let connection = guard.as_ref().ok_or("SQLite 数据库尚未初始化")?;
    let previous_timeout = connection
        .pragma_query_value(None, "busy_timeout", |row| row.get(0))
        .map_err(|error| error.to_string())?;
    connection
        .busy_timeout(EXIT_GEOMETRY_BUSY_TIMEOUT)
        .map_err(|error| error.to_string())?;
    let result = save(connection);
    connection
        .busy_timeout(Duration::from_millis(previous_timeout))
        .map_err(|error| error.to_string())?;
    result
}

/// 找矩形中心所在的显示器；找不到对应显示器时退回当前/主显示器。
pub(crate) fn monitor_for_rect(
    window: &WebviewWindow,
    x: i32,
    y: i32,
    w_px: i32,
    h_px: i32,
) -> Option<tauri::Monitor> {
    window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .find(|m| {
            let pos = m.position();
            let size = m.size();
            let cx = x + w_px / 2;
            let cy = y + h_px / 2;
            cx >= pos.x
                && cx < pos.x + size.width as i32
                && cy >= pos.y
                && cy < pos.y + size.height as i32
        })
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())
}

/// 把窗口矩形夹进它中心所在显示器的工作区；找不到对应显示器时退回当前/主显示器。
/// 坐标一律物理像素（全局坐标系）。
pub(crate) fn clamp_into_work_area(
    window: &WebviewWindow,
    x: i32,
    y: i32,
    w_px: i32,
    h_px: i32,
) -> (i32, i32) {
    let Some(monitor) = monitor_for_rect(window, x, y, w_px, h_px) else {
        return (x, y);
    };
    let area = monitor.work_area();
    let ax = area.position.x;
    let ay = area.position.y;
    let aw = area.size.width as i32;
    let ah = area.size.height as i32;
    (
        x.clamp(ax, (ax + aw - w_px).max(ax)),
        y.clamp(ay, (ay + ah - h_px).max(ay)),
    )
}

/// 每个窗口最后一次「移动」的序号：拖动过程中 Moved 会连续触发，只有停下来之后的那一次
/// 才真正夹取，避免和用户拖动较劲。
static CLAMP_GENERATIONS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, u64>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

/// 窗口停止移动约 300ms 后把它夹回工作区。
///
/// 仅输入框模式的紧凑栏没有标题栏，也没有可以抓的空白区，一旦被拖到屏幕外就再也拿不回来，
/// 所以在拖动停稳后做一次兜底归位；拖动过程中不做，否则会和用户的手抢位置。
pub fn schedule_clamp_into_work_area(app: &AppHandle, label: &str) {
    let generation = {
        let mut generations = CLAMP_GENERATIONS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let entry = generations.entry(label.to_string()).or_insert(0);
        *entry += 1;
        *entry
    };
    let app = app.clone();
    let label = label.to_string();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let latest = {
            let generations = CLAMP_GENERATIONS
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            generations.get(&label).copied().unwrap_or(0)
        };
        // 期间又移动过：交给最新那次调度处理
        if latest != generation {
            return;
        }
        let Some(window) = app.get_webview_window(&label) else {
            return;
        };
        let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) else {
            return;
        };
        let (x, y) = clamp_into_work_area(
            &window,
            position.x,
            position.y,
            size.width as i32,
            size.height as i32,
        );
        if x != position.x || y != position.y {
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        }
    });
}
