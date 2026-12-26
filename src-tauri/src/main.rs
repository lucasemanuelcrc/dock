#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dock_lib::Choice;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::oneshot;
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
            input: event["tool_input"].clone(),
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

fn fullscreen() -> bool {
    let mut state = 0;
    let ok = unsafe { SHQueryUserNotificationState(&mut state) } == 0;
    ok && matches!(state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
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
        }
        Some("PermissionRequest") => {
            let kind = match event["tool_name"].as_str() {
                Some("AskUserQuestion") => "pergunta",
                Some("ExitPlanMode") => "esperando",
                _ => "permissao",
            };
            // Plano se revisa no app; em tela cheia a ilha está escondida.
            if kind == "esperando" || fullscreen() {
                add(&app, "esperando", &event, &project, None);
                return String::new();
            }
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

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_, _, _| {}))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .manage(Shared::default())
        .invoke_handler(tauri::generate_handler![list, decide, answer, release, dismiss, fit, typing])
        .setup(|app| {
            let secret = dock_lib::ensure_secret()?;
            let pipe = dock_lib::pipe_name();
            let handle = app.handle().clone();
            // Falha aqui significa que outro programa já ocupa o canal: melhor não abrir.
            let server = tauri::async_runtime::block_on(async { dock_lib::bind(&pipe) })?;
            tauri::async_runtime::spawn(dock_lib::serve(server, pipe, secret, move |e, p| on_event(handle.clone(), e, p)));

            let auto = CheckMenuItem::with_id(app, "auto", "Abrir com o Windows", true, app.autolaunch().is_enabled().unwrap_or(false), None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let item = auto.clone();
            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().ok_or("sem ícone")?)
                .tooltip("Dock · Um produto Prumo")
                .menu(&Menu::with_items(app, &[&auto, &quit])?)
                .on_menu_event(move |app, ev| match ev.id().as_ref() {
                    "auto" => {
                        let al = app.autolaunch();
                        let _ = if al.is_enabled().unwrap_or(false) { al.disable() } else { al.enable() };
                        let _ = item.set_checked(al.is_enabled().unwrap_or(false));
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            let window = app.get_webview_window("main").ok_or("sem janela")?;
            fit(window.clone(), 156.0, 54.0);
            window.show()?;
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
