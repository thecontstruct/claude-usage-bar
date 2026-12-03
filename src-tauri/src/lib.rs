mod usage;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, Runtime,
};
use tauri_plugin_notification::{NotificationExt, PermissionState};
use usage::{NotifyFlags, NotifyLevel, Snapshot};

const USAGE_REFRESH_SECS: u64 = 5 * 60;

#[allow(dead_code)]
struct TrayState {
    tray_id: String,
}

struct UsagePollState {
    fetching: AtomicBool,
    snapshot: Mutex<Option<Snapshot>>,
    notify_flags: Mutex<HashMap<String, NotifyFlags>>,
    client: reqwest::Client,
}

impl UsagePollState {
    fn new() -> Self {
        Self {
            fetching: AtomicBool::new(false),
            snapshot: Mutex::new(None),
            notify_flags: Mutex::new(HashMap::new()),
            client: usage::build_client().expect("HTTP client"),
        }
    }
}

fn apply_snapshot_to_tray<R: Runtime>(app: &tauri::AppHandle<R>, snapshot: &Snapshot) {
    let _ = update_tray_label(app.clone(), usage::tray_title(&snapshot.accounts));
    if let Some(color) = usage::tray_color(&snapshot.accounts) {
        let _ = update_tray_icon(app.clone(), color.to_string());
    }
}

fn send_notification<R: Runtime>(app: &tauri::AppHandle<R>, title: &str, body: &str) {
    let notification = app.notification();
    let granted = match notification.permission_state() {
        Ok(PermissionState::Granted) => true,
        _ => matches!(
            notification.request_permission(),
            Ok(PermissionState::Granted)
        ),
    };
    if granted {
        let _ = notification.builder().title(title).body(body).show();
    }
}

fn notify_for_snapshot<R: Runtime>(app: &tauri::AppHandle<R>, snapshot: &Snapshot) {
    let Some(state) = app.try_state::<UsagePollState>() else {
        return;
    };
    let mut pending: Vec<(String, String)> = Vec::new();
    if let Ok(mut flags) = state.notify_flags.lock() {
        for account in &snapshot.accounts {
            let Some(percent) = account.session_percent() else {
                continue;
            };
            let entry = flags.entry(account.id.clone()).or_default();
            let reset = account
                .session
                .as_ref()
                .and_then(|m| m.reset_text.clone())
                .map(|t| format!(" Resets in {t}"))
                .unwrap_or_default();
            match usage::notify_decision(entry, percent) {
                Some(NotifyLevel::Critical) => pending.push((
                    format!("Claude Usage Critical ({})", account.name),
                    format!("Session at {percent}%!{reset}"),
                )),
                Some(NotifyLevel::Warning) => pending.push((
                    format!("Claude Usage Warning ({})", account.name),
                    format!("Session at {percent}%.{reset}"),
                )),
                None => {}
            }
        }
    }
    for (title, body) in pending {
        send_notification(app, &title, &body);
    }
}

fn timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Reads every account in parallel, then updates the tray, the alerts and
/// the popup. Returns the new snapshot, or the last one when a refresh is
/// already running.
async fn refresh_all<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Snapshot, String> {
    let Some(state) = app.try_state::<UsagePollState>() else {
        return Err("App is still starting".to_string());
    };
    if state
        .fetching
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return state
            .snapshot
            .lock()
            .ok()
            .and_then(|s| s.clone())
            .ok_or_else(|| "Refresh already in progress".to_string());
    }

    let snapshot = usage::fetch_all(&state.client, usage::load_specs()).await;
    state.fetching.store(false, Ordering::SeqCst);

    eprintln!("[{}] refresh: {}", timestamp(), usage::log_line(&snapshot.accounts));
    if let Ok(mut slot) = state.snapshot.lock() {
        *slot = Some(snapshot.clone());
    }
    apply_snapshot_to_tray(app, &snapshot);
    notify_for_snapshot(app, &snapshot);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit("usage-updated", &snapshot);
    }
    Ok(snapshot)
}

async fn run_usage_poll_loop<R: Runtime>(app: tauri::AppHandle<R>) {
    tokio::time::sleep(Duration::from_secs(2)).await;
    loop {
        let _ = refresh_all(&app).await;
        tokio::time::sleep(Duration::from_secs(USAGE_REFRESH_SECS)).await;
    }
}

#[tauri::command]
fn get_usage_snapshot<R: Runtime>(app: tauri::AppHandle<R>) -> Option<Snapshot> {
    app.try_state::<UsagePollState>()
        .and_then(|state| state.snapshot.lock().ok().and_then(|s| s.clone()))
}

#[tauri::command]
async fn refresh_usage_now<R: Runtime>(app: tauri::AppHandle<R>) -> Result<Snapshot, String> {
    refresh_all(&app).await
}

/// `claude-usage-bar --print-usage` prints the same numbers the menu bar
/// shows, without tokens, then exits. It does not start the app.
fn print_usage_and_exit() -> ! {
    let code = tauri::async_runtime::block_on(async {
        let client = match usage::build_client() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        };
        let snapshot = usage::fetch_all(&client, usage::load_specs()).await;
        print!("{}", usage::describe(&snapshot));
        if snapshot.accounts.iter().any(|a| a.error.is_some()) {
            1
        } else {
            0
        }
    });
    std::process::exit(code);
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

fn hide_to_menu_bar<R: Runtime>(app: &tauri::AppHandle<R>) {
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    #[cfg(target_os = "macos")]
    {
        let main_visible = app
            .get_webview_window("main")
            .and_then(|window| window.is_visible().ok())
            .unwrap_or(false);
        if !main_visible {
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        }
    }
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
    if std::env::args().any(|a| a == "--print-usage") {
        print_usage_and_exit();
    }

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
                                let _ = refresh_all(&app).await;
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
            get_usage_snapshot,
            refresh_usage_now
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
