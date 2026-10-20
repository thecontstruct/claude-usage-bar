use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::WebviewWindowBuilder,
    Emitter, Manager, Runtime,
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const USAGE_REFRESH_SECS: u64 = 5 * 60;

#[allow(dead_code)]
struct TrayState {
    tray_id: String,
}

const CLAUDE_WEBVIEW_LABEL: &str = "claude-session";

struct PageSignal(Mutex<Option<String>>);

struct UsagePollState {
    fetching: AtomicBool,
}

impl UsagePollState {
    fn new() -> Self {
        Self {
            fetching: AtomicBool::new(false),
        }
    }
}

fn store_page_signal<R: Runtime>(window: &tauri::WebviewWindow<R>, title: &str) {
    let Some(encoded) = title.strip_prefix("TAURI:") else {
        return;
    };
    if let Some(state) = window.try_state::<PageSignal>() {
        if let Ok(mut slot) = state.0.lock() {
            *slot = Some(encoded.to_string());
        }
    }
}

fn clear_page_signal<R: Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(state) = app.try_state::<PageSignal>() {
        if let Ok(mut slot) = state.0.lock() {
            *slot = None;
        }
    }
}

fn take_page_signal<R: Runtime>(app: &tauri::AppHandle<R>) -> Option<String> {
    let state = app.try_state::<PageSignal>()?;
    let value = state.0.lock().ok()?.take();
    value
}

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UsageData {
    pub session_percent: Option<i32>,
    pub session_reset_time: Option<String>,
    pub weekly_all_models_percent: Option<i32>,
    pub weekly_all_models_reset: Option<String>,
    pub weekly_sonnet_percent: Option<i32>,
    pub weekly_sonnet_reset: Option<String>,
    pub extra_spent: Option<f64>,
    pub extra_limit: Option<f64>,
    pub extra_balance: Option<f64>,
    pub extra_percent: Option<i32>,
    pub extra_reset: Option<String>,
    pub is_logged_in: bool,
    pub error: Option<String>,
}

/// Get or create the persistent Claude session webview
fn get_or_create_claude_webview<R: Runtime>(
    app: &tauri::AppHandle<R>,
    url: &str,
    navigate: bool,
) -> Result<tauri::WebviewWindow<R>, String> {
    if let Some(existing) = app.get_webview_window(CLAUDE_WEBVIEW_LABEL) {
        if navigate {
            existing
                .eval(&format!("window.location.href = '{}';", url))
                .map_err(|e| format!("Failed to navigate: {}", e))?;
        }
        Ok(existing)
    } else {
        // Create new webview - hidden from dock/taskbar
        WebviewWindowBuilder::new(
            app,
            CLAUDE_WEBVIEW_LABEL,
            tauri::WebviewUrl::External(url.parse().unwrap()),
        )
        .title("Claude")
        .inner_size(500.0, 700.0)
        .visible(false)
        .on_document_title_changed(|window, title| store_page_signal(&window, &title))
        .build()
        .map_err(|e| format!("Failed to create webview: {}", e))
    }
}

const USAGE_FETCH_SCRIPT: &str = r#"
(function() {
(async function() {
    const data = {
        sessionPercent: null,
        sessionResetTime: null,
        weeklyAllModelsPercent: null,
        weeklyAllModelsReset: null,
        weeklySonnetPercent: null,
        weeklySonnetReset: null,
        extraSpent: null,
        extraLimit: null,
        extraBalance: null,
        extraPercent: null,
        extraReset: null,
        isLoggedIn: true,
        error: null
    };

    function asPercent(value) {
        if (value == null || !Number.isFinite(value)) return null;
        const percent = value > 1 ? value : value * 100;
        return Math.round(percent);
    }

    function formatReset(iso) {
        if (!iso) return null;
        const then = Date.parse(iso);
        if (!Number.isFinite(then)) return null;
        const minutesLeft = Math.round((then - Date.now()) / 60000);
        if (minutesLeft <= 0) return 'now';
        if (minutesLeft < 48 * 60) {
            const hours = Math.floor(minutesLeft / 60);
            const minutes = minutesLeft % 60;
            if (hours > 0) return hours + ' hr ' + minutes + ' min';
            return minutes + ' min';
        }
        return new Date(then).toLocaleString(undefined, {
            weekday: 'short',
            hour: 'numeric',
            minute: '2-digit'
        });
    }

    function publish() {
        document.title = 'TAURI:' + encodeURIComponent(JSON.stringify(data));
    }

    function loggedOut() {
        data.isLoggedIn = false;
        data.error = 'Not logged in to Claude.';
        publish();
    }

    try {
        const orgRes = await fetch('https://claude.ai/api/organizations', { credentials: 'include', signal: AbortSignal.timeout(8000) });
        if (orgRes.status === 401 || orgRes.status === 403 || (orgRes.redirected && orgRes.url.includes('/login'))) {
            loggedOut();
            return;
        }
        if (!orgRes.ok) {
            data.error = 'Usage request failed (' + orgRes.status + ').';
            publish();
            return;
        }
        const orgs = await orgRes.json();
        const raw = Array.isArray(orgs) ? orgs : (orgs && (orgs.organizations || orgs.data)) || [orgs];
        const list = Array.isArray(raw) ? raw : [raw];
        const hasChat = (org) => {
            const caps = org && (org.capabilities || []);
            return Array.isArray(caps) && caps.some((cap) => cap === 'chat' || (cap && (cap.name === 'chat' || cap.type === 'chat')));
        };
        const ids = [];
        const pushId = (org) => {
            const id = org && (org.uuid || org.id);
            if (typeof id === 'string' && /^[0-9a-f-]{16,}$/i.test(id) && !ids.includes(id)) ids.push(id);
        };
        list.filter(hasChat).forEach(pushId);
        list.forEach(pushId);
        if (ids.length === 0) {
            data.error = 'No Claude organization was returned.';
            publish();
            return;
        }
        for (const orgId of ids) {
            const usageRes = await fetch('https://claude.ai/api/organizations/' + orgId + '/usage', { credentials: 'include', signal: AbortSignal.timeout(8000) });
            if (usageRes.status === 401 || usageRes.status === 403 || (usageRes.redirected && usageRes.url.includes('/login'))) {
                loggedOut();
                return;
            }
            if (!usageRes.ok) {
                data.error = 'Usage request failed (' + usageRes.status + ').';
                continue;
            }
            const usage = await usageRes.json();
            const five = usage.five_hour || {};
            const week = usage.seven_day || {};
            const sonnet = usage.seven_day_sonnet || {};
            const limits = Array.isArray(usage.limits) ? usage.limits : [];
            let session = asPercent(five.utilization);
            let sessionReset = five.resets_at || null;
            let weekly = asPercent(week.utilization);
            let weeklyReset = week.resets_at || null;
            let sonnetPercent = asPercent(sonnet.utilization);
            let sonnetReset = sonnet.resets_at || null;
            for (const limit of limits) {
                if (!limit) continue;
                const percent = asPercent(limit.percent != null ? limit.percent : limit.utilization);
                if (percent == null) continue;
                const model = limit.scope && limit.scope.model && limit.scope.model.display_name;
                if ((limit.kind === 'session' || limit.group === 'session') && session == null) {
                    session = percent;
                    sessionReset = sessionReset || limit.resets_at;
                } else if (limit.kind === 'weekly_all' && weekly == null) {
                    weekly = percent;
                    weeklyReset = weeklyReset || limit.resets_at;
                } else if (typeof model === 'string' && /sonnet/i.test(model) && sonnetPercent == null) {
                    sonnetPercent = percent;
                    sonnetReset = limit.resets_at;
                }
            }
            if (session == null) continue;
            data.sessionPercent = session;
            data.sessionResetTime = formatReset(sessionReset);
            data.weeklyAllModelsPercent = weekly;
            data.weeklyAllModelsReset = formatReset(weeklyReset);
            data.weeklySonnetPercent = sonnetPercent;
            data.weeklySonnetReset = formatReset(sonnetReset);
            const extra = usage.extra_usage;
            if (extra && extra.is_enabled !== false && (extra.utilization != null || extra.used_credits != null || extra.monthly_limit != null)) {
                data.extraSpent = extra.used_credits ?? extra.used_dollars ?? null;
                data.extraLimit = extra.monthly_limit ?? extra.limit_dollars ?? null;
                data.extraPercent = asPercent(extra.utilization);
                data.extraReset = formatReset(extra.resets_at);
            }
            data.error = null;
            break;
        }
        if (data.sessionPercent == null) {
            data.error = 'Usage response had no session percent.';
        }
    } catch (err) {
        data.error = 'Usage request failed.';
    }
    publish();
})();
})();
"#;

fn should_retry_offscreen(payload: &Option<String>) -> bool {
    payload.is_none()
}

fn reveal_offscreen<R: Runtime>(window: &tauri::WebviewWindow<R>) {
    let _ = window.set_always_on_top(false);
    let _ = window.set_focusable(false);
    let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition::new(
        -32000.0, -32000.0,
    )));
    let _ = window.show();
}

fn conceal_webview<R: Runtime>(app: &tauri::AppHandle<R>, window: &tauri::WebviewWindow<R>) {
    let _ = window.hide();
    let _ = window.set_focusable(true);
    hide_to_menu_bar(app);
}

#[tauri::command]
async fn fetch_usage<R: Runtime>(app: tauri::AppHandle<R>) -> Result<UsageData, String> {
    if let Some(existing) = app.get_webview_window(CLAUDE_WEBVIEW_LABEL) {
        if existing.is_visible().unwrap_or(false) {
            match read_live_href(&app, &existing).await {
                Some(href) if logged_in_claude_url(&href) => {
                    let _ = existing.set_always_on_top(false);
                    let _ = existing.hide();
                }
                _ => {
                    return Ok(UsageData {
                        is_logged_in: false,
                        error: Some("Sign in to Claude is already open.".to_string()),
                        ..Default::default()
                    });
                }
            }
        }
    }

    let webview = get_or_create_claude_webview(&app, "https://claude.ai/", false)?;

    if let Ok(url) = webview.url() {
        let url_str = url.to_string();
        let on_claude = url_str.contains("://claude.ai") || url_str.contains("://www.claude.ai");
        if on_claude && !logged_in_claude_url(&url_str) {
            return Ok(UsageData {
                is_logged_in: false,
                error: Some("Not logged in to Claude.".to_string()),
                ..Default::default()
            });
        }
        if !on_claude && !url_str.starts_with("about:") {
            return Ok(UsageData {
                is_logged_in: false,
                error: Some("Not logged in to Claude.".to_string()),
                ..Default::default()
            });
        }
    }

    // The usage page loads this JSON. Asking for it directly avoids painting
    // the settings screen. A hidden webview sometimes never runs the request,
    // so a timeout parks the same webview off-screen and tries once more.
    let mut payload = read_page_message(&app, &webview, USAGE_FETCH_SCRIPT, 50).await;
    if should_retry_offscreen(&payload) {
        reveal_offscreen(&webview);
        tokio::time::sleep(Duration::from_millis(1500)).await;
        payload = read_page_message(&app, &webview, USAGE_FETCH_SCRIPT, 80).await;
    }
    conceal_webview(&app, &webview);

    let Some(payload) = payload else {
        return Err("Timeout waiting for usage response".to_string());
    };

    match serde_json::from_str::<UsageData>(&payload) {
        Ok(data) => Ok(data),
        Err(e) => Ok(UsageData {
            error: Some(format!("Failed to parse result: {}", e)),
            is_logged_in: true,
            ..Default::default()
        }),
    }
}

fn apply_usage_to_tray<R: Runtime>(app: &tauri::AppHandle<R>, data: &UsageData) {
    let label = if !data.is_logged_in {
        "?".to_string()
    } else if data.error.is_some() || data.session_percent.is_none() {
        "!".to_string()
    } else {
        let weekly = data
            .weekly_all_models_percent
            .map(|w| format!("{}%", w))
            .unwrap_or_else(|| "–".to_string());
        format!("{}% / {}", data.session_percent.unwrap_or(0), weekly)
    };
    let _ = update_tray_label(app.clone(), label);
    if data.is_logged_in && data.error.is_none() {
        if let Some(p) = data.session_percent {
            let color = if p >= 95 {
                "red"
            } else if p >= 80 {
                "orange"
            } else {
                "green"
            };
            let _ = update_tray_icon(app.clone(), color.to_string());
        }
    }
}

fn emit_usage_updated<R: Runtime>(app: &tauri::AppHandle<R>, data: &UsageData) {
    apply_usage_to_tray(app, data);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit("usage-updated", data);
    }
}

async fn refresh_usage_once<R: Runtime>(app: &tauri::AppHandle<R>) {
    let Some(state) = app.try_state::<UsagePollState>() else {
        return;
    };
    if state
        .fetching
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let result = fetch_usage(app.clone()).await;
    state.fetching.store(false, Ordering::SeqCst);

    match result {
        Ok(data) => emit_usage_updated(app, &data),
        Err(err) => {
            eprintln!("usage refresh: {err}");
            let _ = update_tray_label(app.clone(), "!".to_string());
        }
    }
}

async fn run_usage_poll_loop<R: Runtime>(app: tauri::AppHandle<R>) {
    tokio::time::sleep(Duration::from_secs(2)).await;
    loop {
        refresh_usage_once(&app).await;
        tokio::time::sleep(Duration::from_secs(USAGE_REFRESH_SECS)).await;
    }
}

#[tauri::command]
async fn refresh_usage_now<R: Runtime>(app: tauri::AppHandle<R>) -> Result<UsageData, String> {
    let state = app.state::<UsagePollState>();
    if state
        .fetching
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Refresh already in progress".to_string());
    }

    let result = fetch_usage(app.clone()).await;
    state.fetching.store(false, Ordering::SeqCst);

    match result {
        Ok(data) => {
            emit_usage_updated(&app, &data);
            Ok(data)
        }
        Err(err) => {
            let _ = update_tray_label(app.clone(), "!".to_string());
            Err(err)
        }
    }
}

#[tauri::command]
fn update_tray_label<R: Runtime>(app: tauri::AppHandle<R>, label: String) -> Result<(), String> {
    let tray = app.tray_by_id("main-tray").ok_or("Tray not found")?;
    tray.set_title(Some(&label)).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn update_tray_icon<R: Runtime>(app: tauri::AppHandle<R>, color: String) -> Result<(), String> {
    let tray = app.tray_by_id("main-tray").ok_or("Tray not found")?;

    let icon_name = match color.as_str() {
        "green" => "icons/tray-green.png",
        "orange" => "icons/tray-orange.png",
        "red" => "icons/tray-red.png",
        _ => return Err(format!("Unknown color: {}", color)),
    };

    let resource_path = app.path().resource_dir().map_err(|e| e.to_string())?;
    let icon_path = resource_path.join(icon_name);
    let icon = Image::from_path(icon_path).map_err(|e| e.to_string())?;
    tray.set_icon(Some(icon)).map_err(|e| e.to_string())?;
    Ok(())
}

fn present_window<R: Runtime>(app: &tauri::AppHandle<R>, window: &tauri::WebviewWindow<R>) {
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
        let _ = app.show();
    }
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

fn logged_in_claude_url(url: &str) -> bool {
    let without_fragment = url.split('#').next().unwrap_or(url);
    if without_fragment.contains("accounts.google")
        || without_fragment.contains("okta.com")
        || without_fragment.contains("login.microsoftonline.com")
    {
        return false;
    }

    let Some(scheme_end) = without_fragment.find("://") else {
        return false;
    };
    let after_scheme = &without_fragment[scheme_end + 3..];
    let (host, path) = match after_scheme.find('/') {
        Some(index) => (&after_scheme[..index], &after_scheme[index..]),
        None => (after_scheme, "/"),
    };
    let host = host.split(':').next().unwrap_or(host);
    if !(host == "claude.ai" || host.ends_with(".claude.ai")) {
        return false;
    }

    let path = path.split('?').next().unwrap_or(path);
    path != "/login" && !path.starts_with("/login/")
}

async fn read_page_message<R: Runtime>(
    app: &tauri::AppHandle<R>,
    webview: &tauri::WebviewWindow<R>,
    script: &str,
    attempts: u32,
) -> Option<String> {
    clear_page_signal(app);
    webview.eval(script).ok()?;

    for _ in 0..attempts {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Some(encoded) = take_page_signal(app) {
            let _ = webview.eval("document.title = 'Claude';");
            return urlencoding::decode(&encoded).ok().map(|value| value.into_owned());
        }
    }

    None
}

async fn read_live_href<R: Runtime>(
    app: &tauri::AppHandle<R>,
    webview: &tauri::WebviewWindow<R>,
) -> Option<String> {
    read_page_message(
        app,
        webview,
        "document.title = 'TAURI:' + encodeURIComponent(location.href.split('#')[0]);",
        20,
    )
    .await
}

fn hide_to_menu_bar<R: Runtime>(app: &tauri::AppHandle<R>) {
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    #[cfg(target_os = "macos")]
    {
        let main_visible = app
            .get_webview_window("main")
            .and_then(|window| window.is_visible().ok())
            .unwrap_or(false);
        let login_visible = app
            .get_webview_window(CLAUDE_WEBVIEW_LABEL)
            .and_then(|window| window.is_visible().ok())
            .unwrap_or(false);
        if !main_visible && !login_visible {
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        }
    }
}

#[tauri::command]
async fn open_login_window<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    // Use the same persistent webview for login (shares cookies!)
    let webview = get_or_create_claude_webview(&app, "https://claude.ai/login", true)?;

    let _ = webview.center();
    let _ = webview.set_always_on_top(true);
    present_window(&app, &webview);

    // Monitor for successful login (URL changes to claude.ai without /login)
    let app_handle = app.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;

            if let Some(wv) = app_handle.get_webview_window(CLAUDE_WEBVIEW_LABEL) {
                if let Some(href) = read_live_href(&app_handle, &wv).await {
                    if logged_in_claude_url(&href) {
                        let _ = wv.set_always_on_top(false);
                        let _ = wv.hide();
                        hide_to_menu_bar(&app_handle);
                        refresh_usage_once(&app_handle).await;
                        if let Some(main_window) = app_handle.get_webview_window("main") {
                            let _ = main_window.emit("login-success", ());
                        }
                        break;
                    }
                }
                // Check if window is still visible (user might have closed it)
                if !wv.is_visible().unwrap_or(false) {
                    let _ = wv.set_always_on_top(false);
                    hide_to_menu_bar(&app_handle);
                    break;
                }
            } else {
                // Webview was destroyed
                break;
            }
        }
    });

    Ok(())
}

fn show_window_at_tray<R: Runtime>(app: &tauri::AppHandle<R>, tray_x: f64, tray_y: f64, tray_width: f64, tray_height: f64) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            hide_to_menu_bar(app);
        } else {
            // Get scale factor
            let scale_factor = window.scale_factor().unwrap_or(1.0);

            // Convert physical to logical coordinates
            let tray_x_logical = tray_x / scale_factor;
            let tray_y_logical = tray_y / scale_factor;
            let tray_width_logical = tray_width / scale_factor;
            let tray_height_logical = tray_height / scale_factor;

            // Window size
            let window_width = 320.0;

            // Position window centered below tray icon
            let pos_x = tray_x_logical + (tray_width_logical / 2.0) - (window_width / 2.0);
            let pos_y = tray_y_logical + tray_height_logical + 5.0;

            let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition::new(
                pos_x, pos_y,
            )));
            present_window(app, &window);
        }
    }
}

#[cfg(target_os = "macos")]
fn exit_if_already_running() {
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let dir = std::path::PathBuf::from(home)
        .join("Library/Application Support/com.mnapoli.claude-usage-bar");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let file = match std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .open(dir.join("instance.lock"))
    {
        Ok(file) => file,
        Err(_) => return,
    };
    match file.try_lock() {
        Ok(()) => {
            static LOCK: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();
            let _ = LOCK.set(file);
        }
        Err(std::fs::TryLockError::WouldBlock) => std::process::exit(0),
        Err(_) => {}
    }
}

#[cfg(target_os = "macos")]
fn launchctl_succeeds(args: &[&str]) -> bool {
    std::process::Command::new("launchctl")
        .args(args)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn ensure_launch_agent_loaded<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;

    {
        let manager = app.autolaunch();
        if !manager.is_enabled().map_err(|err| err.to_string())? {
            manager.enable().map_err(|err| err.to_string())?;
        }
    }

    let label = app.package_info().name.clone();
    let home = app.path().home_dir().map_err(|err| err.to_string())?;
    let plist = home
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{label}.plist"));
    if !plist.exists() {
        return Err(format!("Launch agent plist missing at {}", plist.display()));
    }

    let uid_output = std::process::Command::new("id")
        .arg("-u")
        .output()
        .map_err(|err| err.to_string())?;
    if !uid_output.status.success() {
        return Err("Failed to read the current user id".to_string());
    }
    let uid = String::from_utf8_lossy(&uid_output.stdout)
        .trim()
        .to_string();
    if uid.is_empty() {
        return Err("Current user id was empty".to_string());
    }

    let service = format!("gui/{uid}/{label}");
    if launchctl_succeeds(&["print", &service]) {
        return Ok(());
    }

    let domain = format!("gui/{uid}");
    let output = std::process::Command::new("launchctl")
        .args(["bootstrap", &domain])
        .arg(&plist)
        .output()
        .map_err(|err| err.to_string())?;
    if output.status.success() || launchctl_succeeds(&["print", &service]) {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.is_empty() {
        Err(format!("launchctl bootstrap exited with {}", output.status))
    } else {
        Err(format!("launchctl bootstrap failed: {stderr}"))
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "macos")]
    exit_if_already_running();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            app.manage(PageSignal(Mutex::new(None)));
            app.manage(UsagePollState::new());

            #[cfg(target_os = "macos")]
            if let Err(err) = ensure_launch_agent_loaded(app.handle()) {
                eprintln!("launch agent: {err}");
            }

            // Create context menu items
            let refresh_item = MenuItem::with_id(app, "refresh", "Refresh", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            // Create menu
            let menu = Menu::with_items(app, &[&refresh_item, &quit_item])?;

            // Load initial tray icon
            let resource_path = app.path().resource_dir().expect("Failed to get resource dir");
            let icon = Image::from_path(resource_path.join("icons/tray-green.png"))
                .unwrap_or_else(|_| app.default_window_icon().unwrap().clone());

            // Build the tray icon
            let _tray = TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .title("--%")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    match event.id.as_ref() {
                        "refresh" => {
                            let app = app.clone();
                            tauri::async_runtime::spawn(async move {
                                refresh_usage_once(&app).await;
                            });
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        // Extract position and size from the rect (physical coordinates)
                        let (pos_x, pos_y) = match rect.position {
                            tauri::Position::Physical(p) => (p.x as f64, p.y as f64),
                            tauri::Position::Logical(p) => (p.x, p.y),
                        };
                        let (width, height) = match rect.size {
                            tauri::Size::Physical(s) => (s.width as f64, s.height as f64),
                            tauri::Size::Logical(s) => (s.width, s.height),
                        };
                        show_window_at_tray(app, pos_x, pos_y, width, height);
                    }
                })
                .build(app)?;

            // Store tray state
            app.manage(Mutex::new(TrayState {
                tray_id: "main-tray".to_string(),
            }));

            // Hide dock icon on macOS (menu bar app only)
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }

            if let Some(window) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::Focused(false) = event {
                        hide_to_menu_bar(&handle);
                    }
                });
            }

            let poll_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                run_usage_poll_loop(poll_handle).await;
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            update_tray_label,
            update_tray_icon,
            fetch_usage,
            refresh_usage_now,
            open_login_window
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
