//! Canal local entre o `dock-hook` e o Dock: named pipe com prova mútua de um segredo.
//! O segredo nunca trafega, então quem só ocupa o nome do pipe não consegue aprovar nada.

pub mod posicao;

use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use tokio::time::{sleep, timeout};

const MAX_LINE: u64 = 4 * 1024 * 1024;
const HANDSHAKE: Duration = Duration::from_secs(3);

pub fn pipe_name() -> String {
    format!(r"\\.\pipe\dock-{}", std::env::var("USERNAME").unwrap_or_default())
}

pub fn secret_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".dock").join("secret"))
}

pub fn read_secret() -> Option<String> {
    let s = std::fs::read_to_string(secret_path()?).ok()?;
    (s.trim().len() >= 32).then(|| s.trim().to_string())
}

/// Só o Dock cria o segredo; o hook apenas lê.
pub fn ensure_secret() -> std::io::Result<String> {
    if let Some(s) = read_secret() {
        return Ok(s);
    }
    let path = secret_path().ok_or_else(|| std::io::Error::other("sem USERPROFILE"))?;
    std::fs::create_dir_all(path.parent().unwrap())?;
    let secret = nonce();
    std::fs::write(path, &secret)?;
    Ok(secret)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn nonce() -> String {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).expect("sem gerador aleatório");
    hex(&b)
}

fn mac(secret: &str, role: &str, client: &str, server: &str) -> String {
    let mut m = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("chave");
    m.update(format!("{role}|{client}|{server}").as_bytes());
    hex(&m.finalize().into_bytes())
}

/// Comparação em tempo constante.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

async fn read_line<R: AsyncRead + Unpin>(r: &mut BufReader<R>) -> Option<String> {
    let mut line = String::new();
    r.take(MAX_LINE).read_line(&mut line).await.ok()?;
    line.ends_with('\n').then(|| line.trim_end().to_string())
}

async fn write_line<W: AsyncWrite + Unpin>(w: &mut W, line: &str) -> Option<()> {
    w.write_all(format!("{line}\n").as_bytes()).await.ok()?;
    w.flush().await.ok()
}

fn field(line: &str, name: &str) -> Option<String> {
    Some(serde_json::from_str::<Value>(line).ok()?.get(name)?.as_str()?.to_string())
}

/// Lado do hook. `None` = sem decisão: o Claude segue e pergunta no app.
pub async fn ask(pipe: &str, secret: &str, event: &Value, project: &str, wait: Duration) -> Option<String> {
    let mut tries = 0;
    let conn = loop {
        match ClientOptions::new().open(pipe) {
            Ok(c) => break c,
            // 231 = pipe ocupado: outra sessão acabou de conectar.
            Err(e) if e.raw_os_error() == Some(231) && tries < 20 => tries += 1,
            Err(_) => return None,
        }
        sleep(Duration::from_millis(50)).await;
    };
    let (r, mut w) = tokio::io::split(conn);
    let mut r = BufReader::new(r);
    let mine = nonce();
    let hello = timeout(HANDSHAKE, async {
        write_line(&mut w, &json!({ "nonce": mine }).to_string()).await?;
        read_line(&mut r).await
    })
    .await
    .ok()??;
    let theirs = field(&hello, "nonce")?;
    if !same(&field(&hello, "mac")?, &mac(secret, "server", &mine, &theirs)) {
        return None;
    }
    let msg = json!({ "mac": mac(secret, "client", &mine, &theirs), "event": event, "project": project });
    timeout(wait, async {
        write_line(&mut w, &msg.to_string()).await?;
        read_line(&mut r).await
    })
    .await
    .ok()?
    .filter(|s| !s.is_empty())
}

pub fn bind(pipe: &str) -> std::io::Result<NamedPipeServer> {
    ServerOptions::new().first_pipe_instance(true).reject_remote_clients(true).create(pipe)
}

/// Lado do Dock. Se o hook for encerrado antes da resposta, o future do `handler` é descartado.
pub async fn serve<H, F>(mut server: NamedPipeServer, pipe: String, secret: String, handler: H)
where
    H: Fn(Value, String) -> F + Send + Sync + 'static,
    F: Future<Output = String> + Send + 'static,
{
    let (handler, secret) = (Arc::new(handler), Arc::new(secret));
    loop {
        let connected = server.connect().await;
        let next = loop {
            match ServerOptions::new().reject_remote_clients(true).create(&pipe) {
                Ok(s) => break s,
                Err(_) => sleep(Duration::from_millis(200)).await,
            }
        };
        let conn = std::mem::replace(&mut server, next);
        if connected.is_ok() {
            tokio::spawn(handle(conn, secret.clone(), handler.clone()));
        }
    }
}

async fn handle<H, F>(conn: NamedPipeServer, secret: Arc<String>, handler: Arc<H>) -> Option<()>
where
    H: Fn(Value, String) -> F,
    F: Future<Output = String>,
{
    let (r, mut w) = tokio::io::split(conn);
    let mut r = BufReader::new(r);
    let mine = nonce();
    let msg = timeout(HANDSHAKE, async {
        let theirs = field(&read_line(&mut r).await?, "nonce")?;
        let hello = json!({ "nonce": mine, "mac": mac(&secret, "server", &theirs, &mine) });
        write_line(&mut w, &hello.to_string()).await?;
        let msg: Value = serde_json::from_str(&read_line(&mut r).await?).ok()?;
        same(msg.get("mac")?.as_str()?, &mac(&secret, "client", &theirs, &mine)).then_some(msg)
    })
    .await
    .ok()??;
    let project = msg.get("project")?.as_str()?.to_string();
    let mut eof = [0u8; 1];
    let answer = tokio::select! {
        a = handler(msg.get("event")?.clone(), project) => a,
        _ = r.read(&mut eof) => return None,
    };
    write_line(&mut w, &answer).await?;
    // Espera o hook ler e fechar antes de soltar o pipe.
    let _ = timeout(HANDSHAKE, r.read(&mut eof)).await;
    Some(())
}

/// Começo da resposta final, sem marcação, para o aviso de término.
pub fn snippet(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !matches!(c, '*' | '`' | '#')).collect();
    let line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(140) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line,
    }
}

/// Som curto e baixo (WAV mono em memória), uma nota após a outra.
pub fn chime(notes: &[f32]) -> Vec<u8> {
    const RATE: u32 = 22_050;
    const LEN: u32 = RATE / 8;
    let size = LEN * 2 * notes.len() as u32;
    let mut wav = Vec::with_capacity(44 + size as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend([16u32.to_le_bytes(), 0x0001_0001u32.to_le_bytes(), RATE.to_le_bytes(), (RATE * 2).to_le_bytes(), 0x0010_0002u32.to_le_bytes()].concat());
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    for hz in notes {
        for i in 0..LEN {
            // Entra rápido e some suave, para não estalar.
            let fade = (i as f32 / 200.0).min(1.0) * (1.0 - i as f32 / LEN as f32);
            let v = (i as f32 * hz * std::f32::consts::TAU / RATE as f32).sin() * fade * 3500.0;
            wav.extend((v as i16).to_le_bytes());
        }
    }
    wav
}

/// O que o usuário clicou.
pub enum Choice {
    Allow,
    Deny,
    Answers(serde_json::Map<String, Value>),
}

/// Monta a saída do hook a partir do pedido original: a tela nunca altera o que será executado.
pub fn hook_output(event: &Value, choice: Choice) -> Option<String> {
    if event["hook_event_name"] != "PermissionRequest" {
        return None;
    }
    let question = event["tool_name"] == "AskUserQuestion";
    let decision = match choice {
        Choice::Allow if !question && event["tool_name"] != "ExitPlanMode" => json!({ "behavior": "allow" }),
        Choice::Deny if !question => json!({ "behavior": "deny", "message": "Negado pelo usuário no Dock" }),
        Choice::Answers(answers) if question => {
            let asked = event["tool_input"]["questions"].as_array()?;
            let complete = asked.len() == answers.len()
                && asked.iter().all(|q| {
                    q["question"].as_str().and_then(|k| answers.get(k)).and_then(Value::as_str).is_some_and(|a| !a.trim().is_empty())
                });
            if !complete {
                return None;
            }
            let mut input = event["tool_input"].clone();
            input.as_object_mut()?.insert("answers".into(), Value::Object(answers));
            json!({ "behavior": "allow", "updatedInput": input })
        }
        _ => return None,
    };
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string())
}
