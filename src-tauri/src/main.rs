#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dock_lib::Choice;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::oneshot;
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION, WS_EX_TRANSPARENT};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::Shell::*;

/// Depois disso o pedido volta para o app do Claude.
const RELEASE_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, Serialize)]
struct Card {
    id: u64,
    /// pergunta | permissao | terminou | esperando
    kind: &'static str,
    session: String,
    project: String,
    title: String,
    tool: String,
    cwd: String,
    input: Value,
}

struct Pending {
    card: Card,
    event: Value,
    reply: Option<oneshot::Sender<String>>,
}

#[derive(Default)]
struct Store {
    next: u64,
    list: Vec<Pending>,
    titles: HashMap<String, String>,
}

type Shared = Mutex<Store>;

fn cards(app: &AppHandle) -> Vec<Card> {
    app.state::<Shared>().lock().unwrap().list.iter().map(|p| p.card.clone()).collect()
}

fn publish(app: &AppHandle) {
    let _ = app.emit("cards", cards(app));
}

fn add(app: &AppHandle, kind: &'static str, event: &Value, project: &str, reply: Option<oneshot::Sender<String>>) -> u64 {
    let text = |k: &str| event[k].as_str().unwrap_or_default().to_string();
    let id = {
        let mut s = app.state::<Shared>().inner().lock().unwrap();
        s.next += 1;
        let session = text("session_id");
        let card = Card {
            id: s.next,
            kind,
            project: project.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("?").to_string(),
            title: s.titles.get(&session).cloned().unwrap_or_default(),
            session,
            tool: text("tool_name"),
            cwd: text("cwd"),
            input: match kind {
                "terminou" => dock_lib::snippet(event["last_assistant_message"].as_str().unwrap_or_default()).into(),
                _ => event["tool_input"].clone(),
            },
        };
        s.list.push(Pending { card, event: event.clone(), reply });
        s.next
    };
    publish(app);
    id
}

fn remove(app: &AppHandle, keep: impl Fn(&Pending) -> bool) {
    app.state::<Shared>().lock().unwrap().list.retain(keep);
    publish(app);
}

/// Tira o cartão quando o pedido termina de qualquer jeito, inclusive se o hook for encerrado.
struct Gone(AppHandle, u64);
impl Drop for Gone {
    fn drop(&mut self) {
        let id = self.1;
        remove(&self.0, |p| p.card.id != id);
    }
}

/// A existência deste arquivo desliga o som.
fn mute_file() -> Option<std::path::PathBuf> {
    Some(dock_lib::secret_path()?.with_file_name("mudo"))
}

fn play(kind: &str) {
    if fullscreen() || mute_file().is_some_and(|f| f.exists()) {
        return;
    }
    static DONE: OnceLock<Vec<u8>> = OnceLock::new();
    static CALL: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = match kind {
        "terminou" => DONE.get_or_init(|| dock_lib::chime(&[660.0])),
        _ => CALL.get_or_init(|| dock_lib::chime(&[660.0, 880.0])),
    };
    // O buffer é estático, então continua válido enquanto toca.
    unsafe { PlaySoundW(wav.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

/// Jogo, apresentação ou janela sem barra de título cobrindo o monitor inteiro.
/// O estado "ocupado" do Windows não serve: sobreposições o ligam sem nada em tela cheia.
fn fullscreen() -> bool {
    let mut state = 0;
    if unsafe { SHQueryUserNotificationState(&mut state) } == 0 && matches!(state, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE) {
        return true;
    }
    unsafe {
        let window = GetForegroundWindow();
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) as usize;
        if window.is_null() || matches!(String::from_utf16_lossy(&class[..len]).as_str(), "Progman" | "WorkerW") {
            return false;
        }
        let mut rect = std::mem::zeroed();
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetWindowRect(window, &mut rect) == 0 || GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY), &mut monitor) == 0 {
            return false;
        }
        let m = monitor.rcMonitor;
        GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0 && GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION && rect.left <= m.left && rect.top <= m.top && rect.right >= m.right && rect.bottom >= m.bottom
    }
}

async fn on_event(app: AppHandle, event: Value, project: String) -> String {
    let session = event["session_id"].as_str().unwrap_or_default().to_string();
    // Um evento novo da sessão torna obsoletos os avisos anteriores dela.
    remove(&app, |p| p.reply.is_some() || p.card.session != session);
    match event["hook_event_name"].as_str() {
        Some("UserPromptSubmit") => {
            let title: String = event["prompt"].as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(48).collect();
            app.state::<Shared>().lock().unwrap().titles.entry(session).or_insert(title);
        }
        Some("Stop") => {
            add(&app, "terminou", &event, &project, None);
            play("terminou");
        }
        Some("PermissionRequest") => {
            let kind = match event["tool_name"].as_str() {
                Some("AskUserQuestion") => "pergunta",
                Some("ExitPlanMode") => "esperando",
                _ => "permissao",
            };
            // Plano se revisa no app; em tela cheia a ilha está escondida.
            if kind == "esperando" || fullscreen() {
                play("esperando");
                add(&app, "esperando", &event, &project, None);
                return String::new();
            }
            play(kind);
            let (tx, rx) = oneshot::channel();
            let id = add(&app, kind, &event, &project, Some(tx));
            let answer = {
                let _gone = Gone(app.clone(), id);
                tokio::time::timeout(RELEASE_AFTER, rx).await.ok().and_then(Result::ok).unwrap_or_default()
            };
            if answer.is_empty() {
                add(&app, "esperando", &event, &project, None);
            }
            return answer;
        }
        _ => {}
    }
    String::new()
}

fn reply(app: &AppHandle, id: u64, choice: Option<Choice>) -> Result<(), String> {
    let mut s = app.state::<Shared>().inner().lock().unwrap();
    let p = s.list.iter_mut().find(|p| p.card.id == id).ok_or("pedido já encerrado")?;
    let out = match choice {
        Some(c) => dock_lib::hook_output(&p.event, c).ok_or("resposta inválida")?,
        None => String::new(),
    };
    p.reply.take().ok_or("pedido já respondido")?.send(out).map_err(|_| "pedido já encerrado".into())
}

#[tauri::command]
fn list(app: AppHandle) -> Vec<Card> {
    cards(&app)
}

#[tauri::command]
fn decide(app: AppHandle, id: u64, allow: bool) -> Result<(), String> {
    reply(&app, id, Some(if allow { Choice::Allow } else { Choice::Deny }))
}

#[tauri::command]
fn answer(app: AppHandle, id: u64, answers: Map<String, Value>) -> Result<(), String> {
    reply(&app, id, Some(Choice::Answers(answers)))
}

/// "Responder no app": solta o pedido sem decisão.
#[tauri::command]
fn release(app: AppHandle, id: u64) -> Result<(), String> {
    reply(&app, id, None)
}

#[tauri::command]
fn dismiss(app: AppHandle, id: u64) {
    remove(&app, |p| p.card.id != id || p.reply.is_some());
}

/// A janela tem o tamanho da ilha, para não bloquear cliques no resto da tela.
#[tauri::command]
fn fit(window: WebviewWindow, width: f64, height: f64) {
    let _ = window.set_size(LogicalSize::new(width, height));
    if let Ok(Some(m)) = window.primary_monitor() {
        let w = (width * m.scale_factor()) as i32;
        let area = m.work_area();
        let _ = window.set_position(PhysicalPosition::new(area.position.x + (area.size.width as i32 - w) / 2, area.position.y));
    }
}

/// A ilha só aceita foco quando o usuário clica para digitar.
#[tauri::command]
fn typing(window: WebviewWindow, on: bool, _state: State<'_, Shared>) {
    let _ = window.set_focusable(on);
    if on {
        let _ = window.set_focus();
    }
}

fn open_panel(app: &AppHandle) {
    let _ = app.emit("abrir", ());
}

fn toggle_sound() -> bool {
    if let Some(f) = mute_file() {
        let _ = if f.exists() { std::fs::remove_file(&f) } else { std::fs::write(&f, "") };
    }
    !mute_file().is_some_and(|f| f.exists())
}

static PANEL_OPEN: AtomicBool = AtomicBool::new(false);

#[tauri::command]
fn panel(open: bool) {
    PANEL_OPEN.store(open, Ordering::Relaxed);
}

/// A ilha não pega foco, então não há "perdeu o foco": observa o botão do mouse fora dela.
fn watch_outside_clicks(window: WebviewWindow) {
    let mut was_down = false;
    loop {
        std::thread::sleep(Duration::from_millis(30));
        // O bit baixo pega cliques que começam e terminam entre duas leituras.
        let [left, right] = [VK_LBUTTON, VK_RBUTTON].map(|k| unsafe { GetAsyncKeyState(k as i32) });
        let down = left < 0 || right < 0;
        let pressed = (down && !was_down) || (left | right) & 1 != 0;
        was_down = down;
        if !pressed || !PANEL_OPEN.load(Ordering::Relaxed) {
            continue;
        }
        let (Ok(c), Ok(p), Ok(s)) = (window.cursor_position(), window.outer_position(), window.outer_size()) else { continue };
        let inside = c.x >= p.x as f64 && c.y >= p.y as f64 && c.x < p.x as f64 + s.width as f64 && c.y < p.y as f64 + s.height as f64;
        if !inside {
            let _ = window.emit("fora", ());
        }
    }
}

#[tauri::command]
fn sound(item: State<'_, CheckMenuItem<tauri::Wry>>) {
    let on = toggle_sound();
    let _ = item.set_checked(on);
    if on {
        play("terminou");
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| open_panel(app)))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .manage(Shared::default())
        .invoke_handler(tauri::generate_handler![list, decide, answer, release, dismiss, fit, typing, sound, panel])
        .setup(|app| {
            let secret = dock_lib::ensure_secret()?;
            let pipe = dock_lib::pipe_name();
            let handle = app.handle().clone();
            // Falha aqui significa que outro programa já ocupa o canal: melhor não abrir.
            let server = tauri::async_runtime::block_on(async { dock_lib::bind(&pipe) })?;
            tauri::async_runtime::spawn(dock_lib::serve(server, pipe, secret, move |e, p| on_event(handle.clone(), e, p)));

            let auto = CheckMenuItem::with_id(app, "auto", "Abrir com o Windows", true, app.autolaunch().is_enabled().unwrap_or(false), None::<&str>)?;
            let sound = CheckMenuItem::with_id(app, "sound", "Som", true, !mute_file().is_some_and(|f| f.exists()), None::<&str>)?;
            let sound_item = sound.clone();
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            app.manage(sound.clone());
            let open = MenuItem::with_id(app, "open", "Abrir o painel", true, None::<&str>)?;
            let item = auto.clone();
            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().ok_or("sem ícone")?)
                .tooltip("Dock · Um produto Prumo")
                .menu(&Menu::with_items(app, &[&open, &sound, &auto, &quit])?)
                .on_menu_event(move |app, ev| match ev.id().as_ref() {
                    "auto" => {
                        let al = app.autolaunch();
                        let _ = if al.is_enabled().unwrap_or(false) { al.disable() } else { al.enable() };
                        let _ = item.set_checked(al.is_enabled().unwrap_or(false));
                    }
                    "sound" => {
                        let _ = sound_item.set_checked(toggle_sound());
                    }
                    "open" => open_panel(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            let window = app.get_webview_window("main").ok_or("sem janela")?;
            fit(window.clone(), 156.0, 54.0);
            window.show()?;
            let watched = window.clone();
            std::thread::spawn(move || watch_outside_clicks(watched));
            std::thread::spawn(move || {
                let mut hidden = false;
                loop {
                    std::thread::sleep(Duration::from_secs(2));
                    let full = fullscreen();
                    if full != hidden {
                        hidden = full;
                        let _ = if full { window.hide() } else { window.show() };
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("o Dock não conseguiu iniciar");
}
