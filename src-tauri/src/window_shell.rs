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

/// 无边框弹幕窗仍保留系统的拖动、缩放能力。设置窗口区域后，Windows 有时
/// 会在 WebView 背后补画标题栏和边框，必须在首次显示之前接管非客户区绘制。
#[cfg(target_os = "windows")]
pub(crate) fn install_borderless_frame(window: &WebviewWindow) -> tauri::Result<()> {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_STYLE, STYLESTRUCT,
                SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
                WM_NCACTIVATE, WM_NCDESTROY, WM_NCPAINT, WM_STYLECHANGING, WS_CAPTION,
            },
        },
    };

    unsafe extern "system" fn frame_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        // Windows 另有独立绘制主题标题栏和边框的消息，拖动时也会触发。
        const WM_NCUAHDRAWCAPTION: u32 = 0x00AE;
        const WM_NCUAHDRAWFRAME: u32 = 0x00AF;
        // 保留 Tao 的激活和焦点事件，仅禁止默认过程绘制原生外框。
        match message {
            WM_NCPAINT | WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => return LRESULT(0),
            WM_NCACTIVATE => return DefSubclassProc(hwnd, message, wparam, LPARAM(-1)),
            // Tao 在切换置顶、透传或显隐时会重写整个样式，不能重新带入标题栏。
            WM_STYLECHANGING if wparam.0 as i32 == GWL_STYLE.0 && lparam.0 != 0 => {
                // SAFETY: 此消息的 lParam 是系统提供的可写 STYLESTRUCT，仅在回调内使用。
                let style = &mut *(lparam.0 as *mut STYLESTRUCT);
                style.styleNew &= !WS_CAPTION.0;
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(frame_proc), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }

    let shell = window.clone();
    window.run_on_main_thread(move || {
        let Ok(hwnd) = shell.hwnd() else { return };
        // SAFETY: 在窗口所属线程安装。回调不持有外部指针，随 HWND 销毁移除。
        let hwnd = HWND(hwnd.0);
        unsafe {
            if !SetWindowSubclass(hwnd, Some(frame_proc), 1, 0).as_bool() {
                log::warn!("弹幕窗无边框绘制初始化失败: {}", shell.label());
                return;
            }
            // 保留 WS_THICKFRAME 以支持边缘缩放，移除会使收缩条被补成标题栏高度的 WS_CAPTION。
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            if style & WS_CAPTION.0 as i32 != 0 {
                SetWindowLongW(hwnd, GWL_STYLE, style & !(WS_CAPTION.0 as i32));
                let _ = SetWindowPos(
                    hwnd, HWND::default(), 0, 0, 0, 0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    })
}

/// 仅允许弹幕窗裁剪自身。半展开时直接裁整个 HWND，玻璃、WebView 与命中区共用轮廓。
#[tauri::command]
pub fn set_danmaku_glass_clip(window: WebviewWindow, progress: f64, radius: f64) -> bool {
    #[cfg(target_os = "windows")]
    {
        if !matches!(
            window.label(),
            crate::commands::room::DANMAKU_WINDOW_LABEL | crate::commands::video_window::LABEL
        ) || !progress.is_finite()
            || !radius.is_finite()
        {
            return false;
        }
        let side = if progress < 1.0 {
            let state = window.state::<crate::AppState>();
            let docks = state.window_docks.lock().unwrap_or_else(|e| e.into_inner());
            let Some(dock) = docks.get(window.label()) else {
                return false;
            };
            if dock.phase == crate::window_dock::DockPhase::Collapsed {
                return false;
            }
            Some(dock.side)
        } else {
            None
        };
        window.hwnd().is_ok_and(|hwnd| {
            clip_glass(
                hwnd.0,
                side,
                progress.clamp(0.0, 1.0),
                radius.clamp(0.0, 64.0),
            )
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, progress, radius);
        false
    }
}

#[cfg(target_os = "windows")]
fn clip_glass(
    handle: *mut std::ffi::c_void,
    side: Option<crate::window_dock::DockSide>,
    progress: f64,
    radius: f64,
) -> bool {
    use crate::window_dock::DockSide;
    use windows::Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::{CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn},
        UI::WindowsAndMessaging::GetWindowRect,
    };

    let hwnd = HWND(handle);
    let mut rect = RECT::default();
    // SAFETY: 句柄来自当前弹幕窗。SetWindowRgn 成功后由系统接管区域，失败时自行释放。
    unsafe {
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return false;
        }
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 {
            return false;
        }
        let (x, width, height) = match side {
            Some(DockSide::Top) => (0, w, (h as f64 * progress).round() as i32),
            Some(edge) => {
                let visible = (w as f64 * progress).round() as i32;
                (
                    if edge == DockSide::Right {
                        w - visible
                    } else {
                        0
                    },
                    visible,
                    h,
                )
            }
            None => (0, w, h),
        };
        let diameter = ((2.0 * radius).round() as i32).min(width).min(height);
        let region = if diameter < 2 {
            CreateRectRgn(x, 0, x + width, height)
        } else {
            // GDI 的圆角区域不含右下边界。
            CreateRoundRectRgn(x, 0, x + width + 1, height + 1, diameter, diameter)
        };
        if region.0.is_null() {
            return false;
        }
        if SetWindowRgn(hwnd, region, true) == 0 {
            let _ = DeleteObject(region);
            return false;
        }
        true
    }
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
            let applied = apply_danmaku_glass(hwnd.0, enabled);
            if !applied {
                use windows::Win32::{
                    Foundation::HWND,
                    Graphics::Gdi::{SetWindowRgn, HRGN},
                };
                // 撤销材质后恢复完整命中区，避免收缩条、仅输入框或普通主题沿用旧裁剪。
                unsafe {
                    SetWindowRgn(HWND(hwnd.0), HRGN::default(), true);
                }
            }
            applied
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
        state: if enabled {
            ACCENT_ENABLE_ACRYLICBLURBEHIND
        } else {
            ACCENT_DISABLED
        },
        // 实测默认策略不裁剪 Acrylic，需让合成器也使用 SetWindowRgn 的区域。
        flags: if enabled { 0x10 } else { 0 },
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
