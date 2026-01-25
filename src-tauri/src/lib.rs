use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::WebviewWindowBuilder,
    Emitter, Manager, Runtime,
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::Duration;

#[allow(dead_code)]
struct TrayState {
    tray_id: String,
}

const CLAUDE_WEBVIEW_LABEL: &str = "claude-session";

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
) -> Result<tauri::WebviewWindow<R>, String> {
    if let Some(existing) = app.get_webview_window(CLAUDE_WEBVIEW_LABEL) {
        // Navigate to the requested URL
        existing
            .eval(&format!("window.location.href = '{}';", url))
            .map_err(|e| format!("Failed to navigate: {}", e))?;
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
        .center()
        .visible(false)
        .skip_taskbar(true)
        .build()
        .map_err(|e| format!("Failed to create webview: {}", e))
    }
}

#[tauri::command]
async fn fetch_usage<R: Runtime>(app: tauri::AppHandle<R>) -> Result<UsageData, String> {
    let webview = get_or_create_claude_webview(&app, "https://claude.ai/settings/usage")?;

    // Make sure it's hidden for fetching
    let _ = webview.hide();

    // Wait for page to load
    tokio::time::sleep(Duration::from_secs(4)).await;

    // Check if redirected to login page
    let url = webview.url().map_err(|e| format!("Failed to get URL: {}", e))?;
    let url_str = url.as_str();

    if url_str.contains("/login") || url_str.contains("accounts.google") {
        return Ok(UsageData {
            is_logged_in: false,
            error: Some("Not logged in to Claude.".to_string()),
            ..Default::default()
        });
    }

    // Execute extraction script that stores result in URL hash
    // (window.__TAURI__ is not available on external pages)
    let extraction_script = r#"
        (function() {
            function extractUsageData() {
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

                function findSectionByText(text) {
                    const allElements = document.querySelectorAll('*');
                    for (const el of allElements) {
                        if (el.childNodes.length === 1 &&
                            el.textContent &&
                            el.textContent.trim() === text) {
                            let parent = el.parentElement;
                            for (let i = 0; i < 5 && parent; i++) {
                                if (parent.textContent && parent.textContent.includes('%')) {
                                    return parent;
                                }
                                parent = parent.parentElement;
                            }
                            return el.parentElement?.parentElement;
                        }
                    }
                    return null;
                }

                function extractPercent(container) {
                    if (!container) return null;
                    const text = container.textContent || '';
                    const match = text.match(/(\d+)%\s*used/);
                    return match ? parseInt(match[1], 10) : null;
                }

                function extractResetTime(container) {
                    if (!container) return null;
                    const text = container.textContent || '';
                    const match = text.match(/Resets?\s+(?:in\s+)?([^\n]+)/i);
                    if (match) {
                        let time = match[1].trim();
                        time = time.replace(/\s*(\d+%|used|Learn more).*$/i, '').trim();
                        return time;
                    }
                    return null;
                }

                const sessionSection = findSectionByText('Current session');
                if (sessionSection) {
                    data.sessionPercent = extractPercent(sessionSection);
                    data.sessionResetTime = extractResetTime(sessionSection);
                }

                const allModelsSection = findSectionByText('All models');
                if (allModelsSection) {
                    data.weeklyAllModelsPercent = extractPercent(allModelsSection);
                    data.weeklyAllModelsReset = extractResetTime(allModelsSection);
                }

                const sonnetSection = findSectionByText('Sonnet only');
                if (sonnetSection) {
                    data.weeklySonnetPercent = extractPercent(sonnetSection);
                    data.weeklySonnetReset = extractResetTime(sonnetSection);
                }

                const extraSection = findSectionByText('Extra usage');
                if (extraSection) {
                    const extraText = extraSection.textContent || '';
                    data.extraPercent = extractPercent(extraSection);
                    data.extraReset = extractResetTime(extraSection);
                    const spentMatch = extraText.match(/[€$£]([\d.]+)\s*spent/);
                    data.extraSpent = spentMatch ? parseFloat(spentMatch[1]) : null;
                    const limitMatch = extraText.match(/[€$£](\d+).*Monthly spending limit/);
                    data.extraLimit = limitMatch ? parseFloat(limitMatch[1]) : null;
                    const balanceMatch = extraText.match(/[€$£]([\d.]+).*Current balance/);
                    data.extraBalance = balanceMatch ? parseFloat(balanceMatch[1]) : null;
                }

                return data;
            }

            const extractedData = extractUsageData();
            // Store result in URL hash so Rust can read it
            window.location.hash = 'TAURI_RESULT:' + encodeURIComponent(JSON.stringify(extractedData));
        })();
    "#;

    webview.eval(extraction_script).map_err(|e| format!("Failed to execute JS: {}", e))?;

    // Poll for result in URL hash
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(500)).await;

        if let Ok(url) = webview.url() {
            let url_str = url.as_str();
            if let Some(hash_pos) = url_str.find("#TAURI_RESULT:") {
                let encoded = &url_str[hash_pos + 14..];
                if let Ok(decoded) = urlencoding::decode(encoded) {
                    match serde_json::from_str::<UsageData>(&decoded) {
                        Ok(data) => {
                            // Clear the hash
                            let _ = webview.eval("window.location.hash = '';");
                            return Ok(data);
                        }
                        Err(e) => {
                            return Ok(UsageData {
                                error: Some(format!("Failed to parse result: {}", e)),
                                is_logged_in: true,
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }
    }

    Err("Timeout waiting for extraction result".to_string())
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

#[tauri::command]
async fn open_login_window<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    // Use the same persistent webview for login (shares cookies!)
    let webview = get_or_create_claude_webview(&app, "https://claude.ai/login")?;

    // Show the window for login
    webview.show().map_err(|e| format!("Failed to show window: {}", e))?;
    webview.set_focus().map_err(|e| format!("Failed to focus window: {}", e))?;

    // Monitor for successful login (URL changes to claude.ai without /login)
    let app_handle = app.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;

            if let Some(wv) = app_handle.get_webview_window(CLAUDE_WEBVIEW_LABEL) {
                if let Ok(url) = wv.url() {
                    let url_str = url.as_str();
                    // If we're on claude.ai but not on login page, login succeeded
                    if url_str.contains("claude.ai") && !url_str.contains("/login") && !url_str.contains("accounts.google") {
                        let _ = wv.hide();
                        // Emit event to trigger refresh
                        if let Some(main_window) = app_handle.get_webview_window("main") {
                            let _ = main_window.emit("login-success", ());
                        }
                        break;
                    }
                }
                // Check if window is still visible (user might have closed it)
                if !wv.is_visible().unwrap_or(false) {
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

            let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition::new(pos_x, pos_y)));
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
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
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.emit("refresh-requested", ());
                            }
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

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![update_tray_label, update_tray_icon, fetch_usage, open_login_window])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
