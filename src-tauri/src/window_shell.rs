//! 主窗口材质与直播、视频弹幕小窗共用的原生窗口配置。
//!
//! 两个小窗是同一「弹幕小窗」的两种内容形态，窗口壳（无边框、透明、置顶、
//! 不进任务栏、可缩放、WebView2 后台节流开关）必须完全一致；尺寸、位置、
//! 吸附与输入框等策略由各自建窗函数处理。

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// 托盘、二次启动和 MCP 可能并发唤起主窗。只创建一个隐藏窗口，显示由调用方决定。
pub(crate) async fn ensure_main_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    let state = app.state::<crate::AppState>();
    let _creation = state.main_window_creation.lock().await;
    if crate::tray::is_quitting(app) {
        return Err("应用正在退出".into());
    }
    if let Some(window) = app.get_webview_window("main") {
        return Ok(window);
    }

    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let config = app.config().app.windows.iter()
            .find(|config| config.label == "main")
            .ok_or_else(|| "找不到主窗口配置".to_string())?;
        let window = WebviewWindowBuilder::from_config(&app, config)
            .and_then(|builder| builder.focused(false).build())
            .map_err(|error| error.to_string())?;
        #[cfg(target_os = "windows")]
        apply_main_window_backdrop(&window);
        Ok(window)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(target_os = "windows")]
pub fn apply_main_window_backdrop(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
        DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };

    let Ok(hwnd) = window.hwnd() else { return };
    let hwnd = HWND(hwnd.0);
    let corners = DWMWCP_ROUND;
    let material = DWMSBT_TRANSIENTWINDOW;
    // Acrylic 在 WebView 后面，由 DWM 合成；需要让 DWM 裁掉同一块背景的四角。
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corners).cast(),
            std::mem::size_of_val(&corners) as u32,
        )
        .and_then(|()| {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                std::ptr::from_ref(&material).cast(),
                std::mem::size_of_val(&material) as u32,
            )
        })
    };
    if let Err(error) = result {
        log::debug!("主窗口系统背景模糊不可用：{error}");
        return;
    }

    // 无边框窗口保留一圈系统非客户区，让 DWM 的背景和外轮廓使用同一套圆角。
    let _ = window.set_shadow(true);
    let border = DWMWA_COLOR_NONE;
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&border).cast(),
            std::mem::size_of_val(&border) as u32,
        )
    };
}

/// 毛玻璃独立于 WebView 的透明度，隐身和仅输入框时必须显式撤销。
/// 返回原生材质是否成功启用。其他平台继续使用应用主题。
#[tauri::command]
pub fn set_danmaku_glass(window: WebviewWindow, enabled: bool, refresh: Option<bool>) -> bool {
    if !matches!(
        window.label(),
        crate::commands::room::DANMAKU_WINDOW_LABEL | crate::commands::video_window::LABEL
    ) {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        window.hwnd().is_ok_and(|hwnd| {
            // 大幅换景后 DWM 偶尔仍显示旧画面，同一轮窗口事件里重置材质。
            if enabled && refresh.unwrap_or(false) {
                apply_danmaku_glass(hwnd.0, false);
            }
            apply_danmaku_glass(hwnd.0, enabled)
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (enabled, refresh);
        false
    }
}

// 小窗使用 WS_EX_NOACTIVATE。主窗的 DWMSBT_TRANSIENTWINDOW 在失焦时会退化为
// 实色，故这里使用系统的 Acrylic AccentPolicy。接口不可用时不影响普通窗。
#[cfg(target_os = "windows")]
fn apply_danmaku_glass(handle: *mut std::ffi::c_void, enabled: bool) -> bool {
    use windows::{
        core::{s, w},
        Win32::{
            Foundation::{BOOL, HWND},
            System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        },
    };

    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Attribute {
        id: u32,
        value: *mut AccentPolicy,
        size: usize,
    }
    type SetAttribute = unsafe extern "system" fn(HWND, *mut Attribute) -> BOOL;
    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
    const ACCENT_DISABLED: u32 = 0;
    let mut policy = AccentPolicy {
        state: if enabled { ACCENT_ENABLE_ACRYLICBLURBEHIND } else { ACCENT_DISABLED },
        flags: 0,
        // Acrylic 需要非零 alpha。明暗和透明度交给上层 UI 控制。
        color: if enabled { 0x01000000 } else { 0 },
        animation: 0,
    };
    let mut attribute = Attribute {
        id: WCA_ACCENT_POLICY,
        value: &mut policy,
        size: std::mem::size_of::<AccentPolicy>(),
    };
    // SAFETY: user32 已由窗口进程加载；两个 C 结构体在整个同步调用期间有效。
    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else { return false };
        let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
            return false;
        };
        let set: SetAttribute = std::mem::transmute(proc);
        set(HWND(handle), &mut attribute).as_bool() && enabled
    }
}

/// 创建统一配置的弹幕小窗 builder。
///
/// 调用方在返回的 builder 上继续追加窗口尺寸/约束后 `build()`。
pub fn build_shell_window<'a>(
    app: &'a AppHandle,
    label: &str,
    url: WebviewUrl,
    title: &str,
) -> tauri::Result<WebviewWindowBuilder<'a, tauri::Wry, AppHandle>> {
    let builder = WebviewWindowBuilder::new(app, label, url)
        .title(title)
        .resizable(true)
        .maximizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .shadow(false)
        // 弹幕小窗全程不进任务栏（对齐 QQ：看直播/吸附时任务栏不留图标）。
        // 系统托盘图标保留，仍可通过托盘或小窗的退出按钮切回主页面。
        .skip_taskbar(true);
    // Windows：小窗保持「不可激活」（WS_EX_NOACTIVATE）。全屏游戏/全屏视频在前台时，
    // 点到小窗会抢走前台，系统随即把任务栏重新拉起盖在画面上。不可激活窗口的点击、
    // 滚动、拖动和按钮照常响应。弹幕发送栏会先尝试使用全屏输入层，
    // 回退和其他文本控件需要聚焦时再显式激活小窗。
    #[cfg(target_os = "windows")]
    let builder = builder.focusable(false);
    // 隐藏到托盘/吸附折叠时 WebView2 会节流后台定时器（Chromium 对隐藏页面
    // 5 分钟后可低至 1 次/分钟），mpegts.js 拉流循环与吸附/透传轮询都依赖 JS
    // 定时器。additional_browser_args 是整体替换而非追加，必须保留 Tauri
    // 默认禁用的 msWebOOUI 等特性。
    #[cfg(target_os = "windows")]
    let builder = builder.additional_browser_args(concat!(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,IntensiveWakeUpThrottling",
        " --disable-background-timer-throttling",
        " --disable-backgrounding-occluded-windows",
        " --disable-renderer-backgrounding",
    ));
    Ok(builder)
}
