use tauri::{Emitter, Manager, State};

use crate::locale::Locale;
use crate::models::settings::Settings;
use crate::settings_store;
use crate::AppState;

/// STT is always available in this build.
#[tauri::command]
pub fn is_stt_available() -> bool {
    true
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    settings_store::load_settings(&state)
}

#[tauri::command]
pub async fn set_locale(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    locale: String,
) -> Result<Locale, String> {
    let locale = Locale::parse(&locale).ok_or("INVALID_LOCALE")?;
    let changed = settings_store::save_locale(&state, locale).map_err(|error| {
        log::warn!("Could not save locale: {error}");
        "LOCALE_SAVE_FAILED"
    })?;
    if changed {
        if let Err(error) = app.emit("locale-changed", ()) {
            log::warn!("Could not notify windows of locale change: {error}");
        }
        crate::locale::refresh_native_ui(&app);
    }
    Ok(locale)
}

#[tauri::command]
pub async fn update_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<(), String> {
    let previous = settings_store::load_settings(&state)?.stt;
    let model_changed = previous.model_id != settings.stt.model_id;
    if model_changed {
        super::stt_download::catalog_entry(&settings.stt.model_id)?;
    }
    let hotwords_changed = settings.stt.model_id == crate::stt::x_asr::MODEL_ID
        && previous.x_asr_hotwords != settings.stt.x_asr_hotwords;

    settings_store::save_settings(&state, &settings)?;

    // 收起条开关同步到内存镜像：吸附几何与轮询读它，不能每次读库。
    // 关掉时若窗口正处于吸附收缩态，重新计算一次几何让命中区撑开
    let dock_enabled = settings.appearance.danmaku_window.dock_enabled;
    let was_enabled = state.dock_enabled.swap(dock_enabled, std::sync::atomic::Ordering::Relaxed);
    if was_enabled != dock_enabled {
        if let Some(window) = app.get_webview_window(crate::commands::room::DANMAKU_WINDOW_LABEL) {
            crate::window_dock::refresh_collapsed_geometry(&app, &window);
        }
    }

    // 背景跟随开关同样走内存镜像：背景颜色约 120ms 采样一次，读库会成为瓶颈
    state.auto_theme_from_background.store(
        settings.appearance.auto_theme_from_background,
        std::sync::atomic::Ordering::Relaxed,
    );

    // 快捷键绑定可能随设置变更：全量重注册（幂等）
    crate::shortcuts::apply_shortcuts(&app);

    if model_changed || hotwords_changed {
        super::stt::restart_running_pipeline(&app, &state).await?;
    }

    Ok(())
}
