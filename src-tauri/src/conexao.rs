//! Ganchos do Dock no `settings.json` do Claude Code. Só mexe nos do próprio Dock.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

const EVENTOS: [(&str, u32); 3] = [("PermissionRequest", 60), ("Stop", 5), ("UserPromptSubmit", 5)];

pub fn arquivo() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".claude").join("settings.json"))
}

fn do_dock(h: &Value) -> bool {
    h["command"].as_str().is_some_and(|c| c.ends_with("dock-hook.exe"))
}

/// Tira os ganchos do Dock e, se `hook` vier, coloca os novos. Recusa formatos que não conhece.
pub fn ajustar(mut settings: Value, hook: Option<&str>) -> Result<Value, String> {
    let estranho = || "O settings.json tem um formato que o Dock não reconhece. Nada foi alterado.".to_string();
    let raiz = settings.as_object_mut().ok_or_else(estranho)?;
    let mut hooks = match raiz.get("hooks") {
        Some(h) => h.as_object().ok_or_else(estranho)?.clone(),
        None => Map::new(),
    };
    let mut vazios = Vec::new();
    for (evento, grupos) in hooks.iter_mut() {
        let grupos = grupos.as_array_mut().ok_or_else(estranho)?;
        let antes = grupos.len();
        grupos.retain_mut(|g| {
            let Some(lista) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let n = lista.len();
            lista.retain(|h| !do_dock(h));
            n == lista.len() || !lista.is_empty()
        });
        if grupos.is_empty() && antes > 0 {
            vazios.push(evento.clone());
        }
    }
    hooks.retain(|evento, _| !vazios.contains(evento));
    if let Some(exe) = hook {
        for (evento, timeout) in EVENTOS {
            let grupos = hooks.entry(evento).or_insert_with(|| json!([])).as_array_mut().ok_or_else(estranho)?;
            grupos.push(json!({ "hooks": [{ "type": "command", "command": exe, "args": [], "timeout": timeout }] }));
        }
    }
    if hooks.is_empty() {
        raiz.remove("hooks");
    } else {
        raiz.insert("hooks".into(), hooks.into());
    }
    Ok(settings)
}

pub fn ligado(settings: &Value, hook: &str) -> bool {
    EVENTOS.iter().all(|(evento, _)| {
        settings["hooks"][evento].as_array().is_some_and(|grupos| grupos.iter().any(|g| g["hooks"].as_array().is_some_and(|l| l.iter().any(|h| h["command"] == hook))))
    })
}

pub fn ler(arquivo: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(arquivo) {
        Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("Não consegui ler o settings.json: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(format!("Não consegui ler o settings.json: {e}")),
    }
}

/// Grava guardando uma cópia do original, e troca o arquivo de uma vez.
pub fn gravar(arquivo: &Path, hook: Option<&str>) -> Result<(), String> {
    let novo = ajustar(ler(arquivo)?, hook)?;
    let texto = serde_json::to_string_pretty(&novo).map_err(|e| e.to_string())?;
    let erro = |e: std::io::Error| format!("Não consegui gravar o settings.json: {e}");
    std::fs::create_dir_all(arquivo.parent().ok_or("caminho sem pasta")?).map_err(erro)?;
    let copia = arquivo.with_file_name("settings.json.antes-do-dock");
    if arquivo.exists() && !copia.exists() {
        std::fs::copy(arquivo, copia).map_err(erro)?;
    }
    let temp = arquivo.with_file_name("settings.json.dock-novo");
    std::fs::write(&temp, texto).map_err(erro)?;
    std::fs::rename(temp, arquivo).map_err(erro)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn liga_e_desliga_sem_tocar_no_resto() {
        let antes = json!({ "z": 1, "a": 2, "hooks": { "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "rtk" }] }], "Stop": [] } });
        let ligados = ajustar(antes.clone(), Some("x/dock-hook.exe")).unwrap();
        assert!(ligado(&ligados, "x/dock-hook.exe") && !ligado(&antes, "x/dock-hook.exe"));
        assert_eq!(ajustar(ligados.clone(), Some("x/dock-hook.exe")).unwrap(), ligados);
        assert_eq!(ligados.as_object().unwrap().keys().next().unwrap(), "z");
        let desligados = ajustar(ligados, None).unwrap();
        assert_eq!(desligados["hooks"]["PreToolUse"], antes["hooks"]["PreToolUse"]);
        assert!(desligados["hooks"]["PermissionRequest"].is_null());
        assert!(ajustar(json!({ "hooks": 3 }), None).is_err());
    }
}
