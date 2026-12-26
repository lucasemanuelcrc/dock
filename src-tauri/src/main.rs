#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dock_lib::conexao;
use dock_lib::guardados;
use dock_lib::posicao::{self, Posicao};
use dock_lib::Choice;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, DragDropEvent, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::oneshot;
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION, WS_EX_TRANSPARENT, EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, ShowWindow, SwitchToThisWindow, SW_RESTORE, WS_EX_TOOLWINDOW};
use windows_sys::Win32::Foundation::{CloseHandle, BOOL, FALSE, HWND, LPARAM, TRUE};
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::System::DataExchange::{GetClipboardSequenceNumber, IsClipboardFormatAvailable, RegisterClipboardFormatW};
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
    /// Quando chegou, em milissegundos.
    at: u64,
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

/// Caixa de seleção do menu, para acompanhar a tela de ajustes.
struct AutoItem(CheckMenuItem<tauri::Wry>);

/// Caminhos na prateleira.
struct Shelf(Mutex<Vec<String>>);

/// Textos copiados. Ficam só na memória: somem ao fechar o Dock.
#[derive(Default)]
struct Copies(Mutex<Vec<String>>);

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
            at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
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
        Some("Stop") if claude_in_front() => {}
        Some("Stop") => {
            add(&app, "terminou", &event, &project, None);
            play("terminou");
        }
        // Sem decisão na hora: o Claude pergunta no próprio app, sem espera.
        Some("PermissionRequest") if claude_in_front() => {}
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
            let mut went_to_claude = false;
            let answer = {
                let _gone = Gone(app.clone(), id);
                let mut rx = rx;
                let deadline = tokio::time::Instant::now() + RELEASE_AFTER;
                loop {
                    // Se a pessoa for para o Claude enquanto o pedido espera, ele vai para lá.
                    match tokio::time::timeout(Duration::from_millis(400), &mut rx).await {
                        Ok(answer) => break answer.unwrap_or_default(),
                        Err(_) if claude_in_front() => {
                            went_to_claude = true;
                            break String::new();
                        }
                        Err(_) if tokio::time::Instant::now() >= deadline => break String::new(),
                        Err(_) => {}
                    }
                }
            };
            if answer.is_empty() && !went_to_claude {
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

fn position_file() -> Option<std::path::PathBuf> {
    Some(dock_lib::secret_path()?.with_file_name("posicao.json"))
}

fn load_position() -> Posicao {
    position_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_position(app: &AppHandle) {
    let position = app.state::<Mutex<Posicao>>().lock().unwrap().clone();
    if let (Some(f), Ok(s)) = (position_file(), serde_json::to_string(&position)) {
        let _ = std::fs::write(f, s);
    }
}

/// Área livre e tamanho da janela, em pixels físicos.
fn place(window: &WebviewWindow, width: u32, height: u32) {
    let Ok(Some(m)) = window.primary_monitor() else { return };
    let area = m.work_area();
    let p = window.app_handle().state::<Mutex<Posicao>>().lock().unwrap().clone();
    let _ = window.set_position(PhysicalPosition::new(
        posicao::lugar(p.ax, area.position.x, area.size.width, width),
        posicao::lugar(p.ay, area.position.y, area.size.height, height),
    ));
}

/// A janela tem o tamanho da ilha, para não bloquear cliques no resto da tela.
#[tauri::command]
fn fit(window: WebviewWindow, width: f64, height: f64) {
    let _ = window.set_size(LogicalSize::new(width, height));
    let scale = window.primary_monitor().ok().flatten().map_or(1.0, |m| m.scale_factor());
    place(&window, (width * scale) as u32, (height * scale) as u32);
}

/// Segue o mouse enquanto o botão está apertado, em linha reta. `false` = foi só um clique.
#[tauri::command]
async fn drag(window: WebviewWindow) -> bool {
    tauri::async_runtime::spawn_blocking(move || follow_mouse(&window)).await.unwrap_or(false)
}

fn follow_mouse(window: &WebviewWindow) -> bool {
    let app = window.app_handle().clone();
    {
        let p = app.state::<Mutex<Posicao>>().inner().lock().unwrap();
        if p.modo != "movel" || p.travado {
            return false;
        }
    }
    let (Ok(start), Ok(from), Ok(size), Ok(Some(m))) = (window.cursor_position(), window.outer_position(), window.outer_size(), window.primary_monitor()) else { return false };
    let area = m.work_area();
    let mut horizontal = None;
    while unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } < 0 {
        std::thread::sleep(Duration::from_millis(10));
        let Ok(now) = window.cursor_position() else { break };
        let (dx, dy) = (now.x - start.x, now.y - start.y);
        if horizontal.is_none() && dx.abs().max(dy.abs()) > 3.0 {
            horizontal = Some(dx.abs() > dy.abs());
        }
        let Some(h) = horizontal else { continue };
        {
            let state = app.state::<Mutex<Posicao>>();
            let mut p = state.lock().unwrap();
            if h {
                p.ax = posicao::fracao(from.x as f64 + dx, area.position.x, area.size.width, size.width);
            } else {
                p.ay = posicao::fracao(from.y as f64 + dy, area.position.y, area.size.height, size.height);
            }
        }
        place(window, size.width, size.height);
    }
    if horizontal.is_some() {
        save_position(&app);
    }
    horizontal.is_some()
}

#[derive(Serialize)]
struct Config {
    modo: String,
    travado: bool,
    som: bool,
    windows: bool,
    copias: bool,
}

#[tauri::command]
fn config(app: AppHandle) -> Config {
    let p = app.state::<Mutex<Posicao>>().lock().unwrap().clone();
    Config { modo: p.modo, travado: p.travado, som: !mute_file().is_some_and(|f| f.exists()), windows: app.autolaunch().is_enabled().unwrap_or(false), copias: history_on() }
}

#[tauri::command]
fn set_position(window: WebviewWindow, mode: String, locked: bool) -> Config {
    let app = window.app_handle().clone();
    {
        let state = app.state::<Mutex<Posicao>>();
        let mut p = state.lock().unwrap();
        p.usar(&mode);
        p.travado = locked;
    }
    save_position(&app);
    if let Ok(size) = window.outer_size() {
        place(&window, size.width, size.height);
    }
    config(app)
}

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Config {
    let auto = app.autolaunch();
    let _ = if on { auto.enable() } else { auto.disable() };
    let _ = app.state::<AutoItem>().0.set_checked(auto.is_enabled().unwrap_or(false));
    config(app)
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
    let mut pressed_outside = false;
    let mut before = None;
    loop {
        std::thread::sleep(Duration::from_millis(30));
        // Onde a janela estava na leitura anterior: um ajuste pode movê-la antes de o clique ser lido.
        let rect = window.outer_position().ok().zip(window.outer_size().ok());
        let previous = std::mem::replace(&mut before, rect);
        // O bit baixo pega cliques que começam e terminam entre duas leituras.
        let [left, right] = [VK_LBUTTON, VK_RBUTTON].map(|k| unsafe { GetAsyncKeyState(k as i32) });
        let down = left < 0 || right < 0;
        let quick = !down && !was_down && (left | right) & 1 != 0;
        let pressed = (down && !was_down) || quick;
        let released = (!down && was_down) || quick;
        was_down = down;
        if !pressed && !released {
            continue;
        }
        let Ok(c) = window.cursor_position() else { continue };
        let outside = ![previous, rect].into_iter().flatten().any(|(p, s)| {
            c.x >= p.x as f64 && c.y >= p.y as f64 && c.x < p.x as f64 + s.width as f64 && c.y < p.y as f64 + s.height as f64
        });
        if pressed {
            pressed_outside = outside;
        }
        if released && pressed_outside && outside && PANEL_OPEN.load(Ordering::Relaxed) {
            let _ = window.emit("fora", ());
        }
    }
}

fn dock_file(name: &str) -> Option<std::path::PathBuf> {
    Some(dock_lib::secret_path()?.with_file_name(name))
}

fn load_shelf() -> Shelf {
    let list = dock_file("prateleira.json").and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok());
    Shelf(Mutex::new(list.unwrap_or_default()))
}

fn shelf_changed(app: &AppHandle) {
    let paths = app.state::<Shelf>().0.lock().unwrap().clone();
    if let (Some(f), Ok(s)) = (dock_file("prateleira.json"), serde_json::to_string(&paths)) {
        let _ = std::fs::write(f, s);
    }
    allow_previews(app, &paths);
    let _ = app.emit("shelf", paths.iter().map(|p| guardados::descrever(p)).collect::<Vec<_>>());
}

fn allow_previews(app: &AppHandle, paths: &[String]) {
    for path in paths.iter().filter(|p| guardados::descrever(p).image) {
        let _ = app.asset_protocol_scope().allow_file(path);
    }
}

#[tauri::command]
fn shelf_list(shelf: State<'_, Shelf>) -> Vec<guardados::Arquivo> {
    shelf.0.lock().unwrap().iter().map(|p| guardados::descrever(p)).collect()
}

/// Tira só da prateleira; o arquivo continua onde está.
#[tauri::command]
fn shelf_remove(app: AppHandle, path: String) {
    app.state::<Shelf>().0.lock().unwrap().retain(|p| *p != path);
    shelf_changed(&app);
}

/// Começa o arrasto para outro programa. Só vale para o que já está na prateleira.
#[tauri::command]
fn shelf_drag(window: WebviewWindow, path: String) {
    if !window.state::<Shelf>().0.lock().unwrap().contains(&path) || !std::path::Path::new(&path).exists() {
        return;
    }
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        // Sempre cópia: o destino nunca pode mover o original.
        let options = drag::Options { mode: drag::DragMode::Copy, ..Default::default() };
        let icon = drag::Image::Raw(include_bytes!("../icons/32x32.png").to_vec());
        if let Err(e) = drag::start_drag(&target, drag::DragItem::Files(vec![path.into()]), icon, |_, _| {}, options) {
            eprintln!("arrasto: {e}");
        }
    });
}

/// Programas de senha marcam o que copiam para não entrar em históricos.
fn private_copy() -> bool {
    ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore", "CanIncludeInClipboardHistory"].iter().any(|name| {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(wide.as_ptr())) != 0 }
    })
}

fn history_on() -> bool {
    !dock_file("sem-copias").is_some_and(|f| f.exists())
}

fn watch_clipboard(app: AppHandle) {
    // O que já estava copiado antes de o Dock abrir fica de fora.
    let mut last = unsafe { GetClipboardSequenceNumber() };
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let now = unsafe { GetClipboardSequenceNumber() };
        if now == last {
            continue;
        }
        if !history_on() || private_copy() {
            last = now;
            continue;
        }
        let text = match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            Ok(text) => text,
            // Outro programa está com a área de transferência aberta: tenta de novo.
            Err(arboard::Error::ClipboardOccupied) => continue,
            Err(_) => String::new(),
        };
        last = now;
        if guardados::vale_guardar(&text) {
            let state = app.state::<Copies>();
            let mut list = state.0.lock().unwrap();
            guardados::no_topo(&mut list, text, guardados::MAX_COPIAS);
            let _ = app.emit("copies", list.clone());
        }
    }
}

#[tauri::command]
fn copies_list(copies: State<'_, Copies>) -> Vec<String> {
    copies.0.lock().unwrap().clone()
}

#[tauri::command]
fn copy_again(text: String) -> bool {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).is_ok()
}

#[tauri::command]
fn copies_remove(app: AppHandle, text: String) {
    let state = app.state::<Copies>();
    let mut list = state.0.lock().unwrap();
    list.retain(|t| *t != text);
    let _ = app.emit("copies", list.clone());
}

fn copies_clear(app: AppHandle) {
    app.state::<Copies>().0.lock().unwrap().clear();
    let _ = app.emit("copies", Vec::<String>::new());
}

#[tauri::command]
fn set_history(app: AppHandle, on: bool) -> Config {
    if let Some(f) = dock_file("sem-copias") {
        let _ = if on { std::fs::remove_file(f) } else { std::fs::write(f, "") };
    }
    if !on {
        copies_clear(app.clone());
    }
    config(app)
}

/// A janela é do app do Claude? (no terminal a janela é de outro programa)
unsafe fn is_claude(window: HWND) -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(window, &mut pid);
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if process.is_null() {
        return false;
    }
    let mut path = [0u16; 512];
    let mut len = path.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
    CloseHandle(process);
    ok && String::from_utf16_lossy(&path[..len as usize]).to_lowercase().ends_with("\\claude.exe")
}

/// Quem está olhando para o Claude não precisa de aviso.
fn claude_in_front() -> bool {
    unsafe { is_claude(GetForegroundWindow()) }
}

/// As sobreposições do app (transparentes ou sem título) não contam como janela dele.
unsafe extern "system" fn find_claude(window: HWND, found: LPARAM) -> BOOL {
    let ex = GetWindowLongW(window, GWL_EXSTYLE) as u32;
    if IsWindowVisible(window) == 0 || ex & (WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW) != 0 || GetWindowTextLengthW(window) == 0 || !is_claude(window) {
        return TRUE;
    }
    *(found as *mut HWND) = window;
    FALSE
}

/// `false` = o app do Claude não está aberto.
#[tauri::command]
fn open_claude() -> bool {
    let mut window: HWND = std::ptr::null_mut();
    unsafe {
        EnumWindows(Some(find_claude), &mut window as *mut HWND as LPARAM);
        if window.is_null() {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        // SetForegroundWindow é recusado aqui: o clique vai para o processo do WebView, não para este.
        SwitchToThisWindow(window, TRUE);
    }
    true
}

#[tauri::command]
fn sound(app: AppHandle, item: State<'_, CheckMenuItem<tauri::Wry>>) -> Config {
    let on = toggle_sound();
    let _ = item.set_checked(on);
    if on {
        play("terminou");
    }
    config(app)
}

/// O `dock-hook.exe` que veio junto deste programa.
fn hook_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?.with_file_name("dock-hook.exe");
    exe.exists().then(|| exe.to_string_lossy().replace('\\', "/"))
}

#[derive(serde::Serialize)]
struct Conexao {
    ligado: bool,
    arquivo: String,
    hook: String,
}

#[tauri::command]
fn connection() -> Result<Conexao, String> {
    let arquivo = conexao::arquivo().ok_or("sem pasta do usuário")?;
    let hook = hook_path().ok_or("Falta o dock-hook.exe ao lado do Dock. Reinstale.")?;
    let ligado = conexao::ligado(&conexao::ler(&arquivo)?, &hook);
    Ok(Conexao { ligado, arquivo: arquivo.to_string_lossy().into_owned(), hook })
}

/// Só é chamado pelo botão de confirmar, depois de a tela mostrar o que muda.
#[tauri::command]
fn set_connection(on: bool) -> Result<Conexao, String> {
    let atual = connection()?;
    conexao::gravar(std::path::Path::new(&atual.arquivo), on.then_some(atual.hook.as_str()))?;
    connection()
}

fn main() {
    // Chamado pelo desinstalador: tira os ganchos para o Claude não procurar um programa que sumiu.
    if std::env::args().any(|a| a == "--desconectar") {
        if let Some(arquivo) = conexao::arquivo().filter(|a| a.exists()) {
            let _ = conexao::gravar(&arquivo, None);
        }
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| open_panel(app)))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .manage(Shared::default())
        .manage(load_shelf())
        .manage(Copies::default())
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match event {
                // Arquivo chegando: abre a prateleira para a pessoa ver onde soltar.
                WindowEvent::DragDrop(DragDropEvent::Enter { .. }) => {
                    let _ = app.emit("arrastando", ());
                }
                WindowEvent::DragDrop(DragDropEvent::Leave) => {
                    let _ = app.emit("soltou", ());
                }
                WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                    let _ = app.emit("soltou", ());
                    let state = app.state::<Shelf>();
                    let mut list = state.0.lock().unwrap();
                    for path in paths.iter().rev() {
                        guardados::no_topo(&mut list, path.to_string_lossy().into_owned(), guardados::MAX_ARQUIVOS);
                    }
                    drop(list);
                    shelf_changed(app);
                }
                _ => {}
            }
        })
        .manage(Mutex::new(load_position()))
        .invoke_handler(tauri::generate_handler![list, decide, answer, release, dismiss, fit, typing, sound, panel, drag, config, set_position, set_autostart, open_claude, shelf_list, shelf_remove, shelf_drag, copies_list, copy_again, copies_remove, set_history, connection, set_connection])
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
            app.manage(AutoItem(auto.clone()));
            let open = MenuItem::with_id(app, "open", "Abrir o painel", true, None::<&str>)?;
            let item = auto.clone();
            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().ok_or("sem ícone")?)
                .tooltip("Dock")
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
            // A janela precisa nascer visível (tauri.conf.json): escondida, o WebView2 se registra depois e recusa arquivos soltos.
            window.show()?;
            let paths = app.state::<Shelf>().0.lock().unwrap().clone();
            allow_previews(app.handle(), &paths);
            let watched = window.clone();
            std::thread::spawn(move || watch_outside_clicks(watched));
            let handle = app.handle().clone();
            std::thread::spawn(move || watch_clipboard(handle));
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
