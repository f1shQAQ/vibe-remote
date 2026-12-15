#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use vibe_remote_core::bridge::{Decision, Hub, Server, Shown};
use vibe_remote_core::config::Config;
use vibe_remote_core::integrations::{self, Agent, Info};
use vibe_remote_core::runtime::{self, Command, Event, Status};
use vibe_remote_core::{bridge, paths};

struct App {
    config: Mutex<Config>,
    status: Mutex<Status>,
    hub: Arc<Hub>,
    pad: runtime::Handle,
    /// Taken on exit: the pad thread is joined and the approval service stopped.
    running: Mutex<Option<(JoinHandle<()>, Option<Server>)>>,
    warning: Mutex<Option<String>>,
}

#[derive(Serialize)]
struct Snapshot {
    config: Config,
    status: Status,
    approval: Option<Shown>,
    warning: Option<String>,
    autostart: bool,
    platform: &'static str,
    version: &'static str,
}

type Result<T> = std::result::Result<T, String>;

#[tauri::command]
fn snapshot(app: AppHandle, state: State<App>) -> Snapshot {
    Snapshot {
        config: state.config.lock().unwrap().clone(),
        status: state.status.lock().unwrap().clone(),
        approval: state.hub.front(),
        warning: state.warning.lock().unwrap().clone(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        platform: std::env::consts::OS,
        version: env!("CARGO_PKG_VERSION"),
    }
}

fn apply(state: &App, config: Config) -> Result<Config> {
    let config = config.sanitized();
    let mut current = state.config.lock().unwrap();
    config.save(&paths::config_file())?;
    *current = config.clone();
    state.pad.send(Command::Config(Box::new(config.clone())));
    Ok(config)
}

#[tauri::command]
fn save_config(state: State<App>, config: Config) -> Result<Config> {
    apply(&state, config)
}

#[tauri::command]
fn reset_config(state: State<App>) -> Result<Config> {
    apply(&state, Config::default())
}

#[tauri::command]
async fn export_config(app: AppHandle) -> Result<bool> {
    let Some(file) = app.dialog().file().add_filter("JSON", &["json"]).set_file_name("vibe-remote.json").blocking_save_file() else {
        return Ok(false);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let config = app.state::<App>().config.lock().unwrap().clone();
    config.save(&path).map(|_| true)
}

#[tauri::command]
async fn import_config(app: AppHandle) -> Result<Option<Config>> {
    let Some(file) = app.dialog().file().add_filter("JSON", &["json"]).blocking_pick_file() else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("读取文件失败：{e}"))?;
    apply(&app.state::<App>(), Config::parse(&text)?).map(Some)
}

#[tauri::command]
fn toggle_pause(state: State<App>) {
    state.pad.send(Command::TogglePause);
}

#[tauri::command]
fn force_profile(state: State<App>, id: Option<String>) {
    state.pad.send(Command::ForceProfile(id));
}

#[tauri::command]
fn choose_pad(state: State<App>, id: Option<usize>) {
    state.pad.send(Command::ChoosePad(id));
}

#[tauri::command]
fn launch_voice(state: State<App>) {
    state.pad.send(Command::LaunchVoice);
}

#[tauri::command]
fn test_rumble(state: State<App>) {
    state.pad.send(Command::Rumble);
}

#[tauri::command]
fn decide(state: State<App>, id: u64, allow: bool) -> bool {
    state.hub.decide(id, if allow { Decision::Allow } else { Decision::Deny })
}

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<()> {
    let auto = app.autolaunch();
    if on { auto.enable() } else { auto.disable() }.map_err(|e| format!("设置开机自启失败：{e}"))
}

fn hook_program() -> Result<std::path::PathBuf> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(exe.with_file_name(format!("vibe-remote-hook{}", std::env::consts::EXE_SUFFIX)))
}

#[tauri::command]
fn agents() -> Result<Vec<Info>> {
    let hook = hook_program()?;
    Ok(Agent::ALL.map(|a| integrations::info(a, &a.file(), &hook)).into())
}

#[tauri::command]
fn connect_agent(agent: Agent, on: bool) -> Result<Vec<Info>> {
    if on {
        integrations::connect(agent, &agent.file(), &hook_program()?)?;
    } else {
        integrations::disconnect(agent, &agent.file())?;
    }
    agents()
}

/// The overlay measures itself, so the window is exactly as large as its content.
#[tauri::command]
fn show_overlay(app: AppHandle, height: f64) -> Result<()> {
    const WIDTH: f64 = 420.0;
    let w = app.get_webview_window("overlay").ok_or("no overlay")?;
    let place = || -> tauri::Result<()> {
        w.set_size(LogicalSize::new(WIDTH, height.clamp(40.0, 640.0)))?;
        if let Some(m) = w.primary_monitor()? {
            let (area, scale) = (m.work_area(), m.scale_factor());
            let x = area.position.x + area.size.width as i32 - ((WIDTH + 16.0) * scale) as i32;
            w.set_position(PhysicalPosition::new(x, area.position.y + (16.0 * scale) as i32))?;
        }
        if !w.is_visible()? {
            w.show()?;
        }
        w.set_always_on_top(true)
    };
    place().map_err(|e| e.to_string())
}

#[tauri::command]
fn hide_overlay(app: AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.hide();
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Says once that the app is still there after its window closed.
fn tray_hint(app: &AppHandle) {
    if std::fs::File::create_new(paths::tray_hint_file()).is_ok() {
        let _ = app.emit("notice", "VibeRemote 仍在系统托盘运行，手柄照常可用。要退出，请右键托盘图标选“退出”。图标可能收在任务栏的“^”里。");
    }
}

/// Lets go of every key and stops the helpers. Afterwards nothing of the mapping is left.
fn shut_down(app: &AppHandle) {
    let state = app.state::<App>();
    let running = state.running.lock().unwrap().take();
    if let Some((thread, server)) = running {
        state.pad.send(Command::Quit);
        let _ = thread.join();
        drop(server);
    }
}

fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (config, mut warning) = Config::load(&paths::config_file());
    let handle = app.handle().clone();
    let hub = Hub::new(move |shown, _| {
        let _ = handle.emit("approval", shown);
    });
    let server = bridge::serve(hub.clone(), Some(paths::bridge_file()));
    if let Err(e) = &server {
        warning.get_or_insert(format!("审批服务没有启动：{e}"));
    }
    let handle = app.handle().clone();
    let (pad, thread) = runtime::spawn(config.clone(), hub.clone(), move |event| match event {
        Event::Status(s) => {
            if let Some(app) = handle.try_state::<App>() {
                *app.status.lock().unwrap() = s.clone();
            }
            let _ = handle.emit("status", s);
        }
        Event::Notice(text) => {
            #[cfg(debug_assertions)]
            eprintln!("notice: {text}");
            let _ = handle.emit("notice", text);
        }
    });
    app.manage(App {
        config: Mutex::new(config),
        status: Default::default(),
        hub,
        pad,
        running: Mutex::new(Some((thread, server.ok()))),
        warning: Mutex::new(warning),
    });

    let hidden = std::env::args().any(|a| a == "--hidden");
    let main = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("VibeRemote")
        .inner_size(1120.0, 760.0)
        .min_inner_size(920.0, 600.0)
        .center()
        // An invisible window would still take the focus away from the program in front.
        .focused(!hidden)
        .visible(false)
        .build()?;
    if !hidden {
        main.show()?;
    }
    WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("overlay.html".into()))
        .title("VibeRemote 审批")
        .inner_size(420.0, 200.0)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()?;

    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "show", "打开 VibeRemote", true, None::<&str>)?,
            &MenuItem::with_id(app, "pause", "暂停 / 恢复映射", true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?,
        ],
    )?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().ok_or("missing icon")?.clone())
        .tooltip("VibeRemote")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "show" => show_main(app),
            "pause" => app.state::<App>().pad.send(Command::TogglePause),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            save_config,
            reset_config,
            export_config,
            import_config,
            toggle_pause,
            force_profile,
            choose_pad,
            launch_voice,
            test_rumble,
            decide,
            set_autostart,
            agents,
            connect_agent,
            show_overlay,
            hide_overlay
        ])
        .setup(setup)
        .on_window_event(|window, event| {
            if let (WindowEvent::CloseRequested { api, .. }, "main") = (event, window.label()) {
                let app = window.app_handle();
                if app.state::<App>().config.lock().unwrap().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                    tray_hint(app);
                } else {
                    app.exit(0);
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("start VibeRemote")
        .run(|app, event| match event {
            RunEvent::Exit => shut_down(app),
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => show_main(app),
            _ => {}
        });
}
