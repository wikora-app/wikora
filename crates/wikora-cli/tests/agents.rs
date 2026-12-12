//! Testes de ponta a ponta: agentes, chaves e MCP pela entrada e saída padrão.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

fn wikora(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wikora"))
        .args(args)
        .current_dir(dir)
        .env("WIKORA_AUTHOR", "human:revisora")
        .env_remove("WIKORA_AGENT_ID")
        .env_remove("WIKORA_API_KEY")
        .output()
        .expect("o binário wikora deve rodar")
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let o = wikora(dir, args);
    assert!(o.status.success(), "wikora {args:?} falhou:\n{}", text(&o));
    text(&o)
}

fn field(out: &str, label: &str) -> String {
    out.lines()
        .find_map(|l| l.trim().strip_prefix(label))
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|| panic!("faltou “{label}” na saída:\n{out}"))
}

fn new_vault_with_agent() -> (tempfile::TempDir, String, String) {
    let tmp = tempfile::tempdir().unwrap();
    ok(tmp.path(), &["init"]);
    let out = ok(tmp.path(), &["agent", "add", "claude"]);
    (tmp, field(&out, "ID:"), field(&out, "Chave:"))
}

/// Roda `wikora mcp`, manda as mensagens (uma por linha) e devolve as respostas.
fn mcp(dir: &Path, id: &str, key: &str, messages: &[&str]) -> (Output, Vec<Value>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_wikora"))
        .arg("mcp")
        .current_dir(dir)
        .env("WIKORA_AGENT_ID", id)
        .env("WIKORA_API_KEY", key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for m in messages {
            stdin.write_all(m.as_bytes()).unwrap();
            stdin.write_all(b"\n").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    let responses =
        String::from_utf8_lossy(&out.stdout).lines().map(|l| serde_json::from_str(l).expect(l)).collect();
    (out, responses)
}

#[test]
fn agent_add_mostra_chave_uma_vez_e_configuracao() {
    let tmp = tempfile::tempdir().unwrap();
    ok(tmp.path(), &["init"]);
    let out = ok(tmp.path(), &["agent", "add", "claude", "--scopes", "read"]);
    let id = field(&out, "ID:");
    let key = field(&out, "Chave:");
    assert!(id.starts_with("agt_") && key.starts_with("wk_live_"), "{out}");
    assert!(out.contains("\"WIKORA_API_KEY\"") && out.contains("\"command\": \"wikora\""), "{out}");
    assert!(out.contains("http://127.0.0.1:8765/v1/mcp"), "{out}");

    let stored = std::fs::read_to_string(tmp.path().join(".wikora/agents.json")).unwrap();
    assert!(!stored.contains(&key), "a chave não fica gravada");

    let list = ok(tmp.path(), &["agent", "list"]);
    assert!(list.contains("claude") && list.contains("read") && list.contains("último uso: nunca"), "{list}");
    assert!(!list.contains(&key));

    let dup = wikora(tmp.path(), &["agent", "add", "claude"]);
    assert_eq!(dup.status.code(), Some(2));
    let bad = wikora(tmp.path(), &["agent", "add", "x", "--scopes", "escrever"]);
    assert!(text(&bad).contains("permissão desconhecida"), "{}", text(&bad));

    ok(tmp.path(), &["agent", "revoke", "claude"]);
    assert!(ok(tmp.path(), &["agent", "list"]).contains("[revogado]"));
}

#[test]
fn mcp_pelo_terminal_busca_le_e_propoe() {
    let (tmp, id, key) = new_vault_with_agent();
    let (out, r) = mcp(
        tmp.path(),
        &id,
        &key,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"teste","version":"1"}}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search","arguments":{"query":"tipados"}}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"propose_write","arguments":{"title":"Resumo do agente","body":"Ver [[Links tipados]].","summary":"resume o cofre"}}}"#,
        ],
    );
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(r.len(), 3, "a notificação não tem resposta");
    assert_eq!(r[0]["result"]["serverInfo"]["name"], "wikora");
    assert!(r[1]["result"]["content"][0]["text"].as_str().unwrap().contains("Links tipados"));
    assert!(r[2]["result"]["content"][0]["text"].as_str().unwrap().contains("aguarda revisão humana"));
    assert!(String::from_utf8_lossy(&out.stderr).contains("conectado como agent:claude"));

    let review = ok(tmp.path(), &["review"]);
    assert!(
        review.contains("agent:claude")
            && review.contains("“Resumo do agente”")
            && review.contains("resume o cofre"),
        "{review}"
    );
    let audit = ok(tmp.path(), &["audit"]);
    assert!(
        audit.contains("agent:claude  search  ok") && audit.contains("agent:claude  propose_write  ok"),
        "{audit}"
    );
}

#[test]
fn mcp_recusa_credenciais_erradas_ou_revogadas() {
    let (tmp, id, key) = new_vault_with_agent();
    let (out, r) = mcp(tmp.path(), &id, "wk_live_errada", &[r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#]);
    assert_eq!(out.status.code(), Some(2));
    assert!(r.is_empty());
    assert!(text(&out).contains("credenciais inválidas"), "{}", text(&out));
    assert!(ok(tmp.path(), &["audit"]).contains("mcp stdio  denied"));

    ok(tmp.path(), &["agent", "revoke", &id]);
    let (out, _) = mcp(tmp.path(), &id, &key, &[r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#]);
    assert_eq!(out.status.code(), Some(2), "agente revogado não entra");
}

#[test]
fn serve_nao_abre_para_a_rede_sem_pedir() {
    let (tmp, _, _) = new_vault_with_agent();
    let o = wikora(tmp.path(), &["serve", "--host", "0.0.0.0"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("--allow-remote"), "{}", text(&o));
}
