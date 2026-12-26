use dock_lib::{ask, bind, chime, hook_output, serve, snippet, Choice};
use serde_json::{json, Value};
use std::time::Duration;

const SECRET: &str = "segredo-de-teste-segredo-de-teste";

fn pipe(name: &str) -> String {
    format!(r"\\.\pipe\dock-teste-{name}-{}", std::process::id())
}

async fn start(name: &str) -> String {
    let p = pipe(name);
    let server = bind(&p).unwrap();
    tokio::spawn(serve(server, p.clone(), SECRET.into(), |e: Value, project| async move {
        if e["espera"] == true {
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
        format!("ok:{project}")
    }));
    p
}

#[tokio::test]
async fn responde_quem_tem_o_segredo() {
    let p = start("ok").await;
    for _ in 0..3 {
        assert_eq!(ask(&p, SECRET, &json!({}), "loja", Duration::from_secs(5)).await, Some("ok:loja".into()));
    }
}

#[tokio::test]
async fn segredo_errado_nao_recebe_decisao() {
    let p = start("errado").await;
    assert_eq!(ask(&p, "outro-segredo-outro-segredo-outro", &json!({}), "x", Duration::from_secs(5)).await, None);
}

#[tokio::test]
async fn dock_fechado_ou_lento_nao_decide() {
    assert_eq!(ask(&pipe("ninguem"), SECRET, &json!({}), "x", Duration::from_secs(5)).await, None);
    let p = start("lento").await;
    assert_eq!(ask(&p, SECRET, &json!({ "espera": true }), "x", Duration::from_millis(300)).await, None);
}

#[test]
fn trecho_curto_sem_marcacao_e_som_valido() {
    assert_eq!(snippet("## Feito\n\n**Tudo** `certo`."), "Feito Tudo certo.");
    let longo = snippet(&"ação ".repeat(100));
    assert!(longo.ends_with('…') && longo.chars().count() <= 141);
    let wav = chime(&[660.0, 880.0]);
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize, wav.len() - 44);
}

#[test]
fn so_o_clique_certo_vira_decisao() {
    let cmd = json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "ls" } });
    assert!(hook_output(&cmd, Choice::Allow).unwrap().contains(r#""behavior":"allow""#));
    assert!(hook_output(&cmd, Choice::Deny).unwrap().contains(r#""behavior":"deny""#));
    assert!(hook_output(&cmd, Choice::Answers(Default::default())).is_none());

    let q = json!({ "hook_event_name": "PermissionRequest", "tool_name": "AskUserQuestion",
        "tool_input": { "questions": [{ "question": "Cor?" }] } });
    assert!(hook_output(&q, Choice::Allow).is_none());
    assert!(hook_output(&q, Choice::Answers(Default::default())).is_none());
    let answers = json!({ "Cor?": "Verde" }).as_object().unwrap().clone();
    let out: Value = serde_json::from_str(&hook_output(&q, Choice::Answers(answers)).unwrap()).unwrap();
    let input = &out["hookSpecificOutput"]["decision"]["updatedInput"];
    assert_eq!(input["answers"]["Cor?"], "Verde");
    assert_eq!(input["questions"], q["tool_input"]["questions"]);

    assert!(hook_output(&json!({ "hook_event_name": "Stop" }), Choice::Allow).is_none());
}
