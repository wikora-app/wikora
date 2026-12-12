//! Protocolo MCP (Model Context Protocol) sobre JSON-RPC 2.0.
//!
//! Implementa o necessário para um agente usar o cofre como servidor de ferramentas:
//! `initialize`, `ping`, `tools/list` e `tools/call`. A mesma sessão serve a entrada e saída
//! padrão (`wikora mcp`) e o HTTP (`POST /v1/mcp`).

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::agents::AgentRecord;
use crate::service::{NewNote, Service};
use crate::{Error, VERSION};

/// Versões do protocolo que este servidor aceita (a primeira é a preferida).
pub const SUPPORTED_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// Uma sessão MCP de um agente já autenticado.
pub struct McpSession<'a> {
    service: &'a Service,
    agent: AgentRecord,
}

impl<'a> McpSession<'a> {
    pub fn new(service: &'a Service, agent: AgentRecord) -> Self {
        McpSession { service, agent }
    }

    /// Trata uma mensagem em texto. Devolve a resposta em texto (uma linha), ou `None` para
    /// notificações.
    pub fn handle_text(&self, text: &str) -> Option<String> {
        let response = match serde_json::from_str::<Value>(text) {
            Ok(msg) => self.handle(&msg),
            Err(e) => Some(error(Value::Null, PARSE_ERROR, &format!("JSON inválido: {e}"))),
        };
        response.map(|v| v.to_string())
    }

    /// Trata uma mensagem JSON-RPC. Notificações (sem `id`) não têm resposta.
    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let Some(obj) = msg.as_object() else {
            return Some(error(Value::Null, INVALID_REQUEST, "esperado um objeto JSON-RPC"));
        };
        let id = obj.get("id").cloned();
        let method = obj.get("method").and_then(Value::as_str);
        if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") || method.is_none() {
            // Respostas do cliente (sem método) e mensagens malformadas sem id são ignoradas.
            return id.map(|id| error(id, INVALID_REQUEST, "mensagem JSON-RPC 2.0 inválida"));
        }
        let id = id?; // notificação: nada a responder
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        Some(match method.unwrap_or_default() {
            "initialize" => success(id, self.initialize(&params)),
            "ping" => success(id, json!({})),
            "tools/list" => success(id, json!({ "tools": tools() })),
            "tools/call" => match self.call(&params) {
                Ok(result) => success(id, result),
                Err(msg) => error(id, INVALID_PARAMS, &msg),
            },
            other => error(id, METHOD_NOT_FOUND, &format!("método desconhecido: {other}")),
        })
    }

    fn initialize(&self, params: &Value) -> Value {
        let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
        let version =
            SUPPORTED_VERSIONS.iter().find(|v| **v == asked).copied().unwrap_or(SUPPORTED_VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "wikora", "title": "Wikora", "version": VERSION },
            "instructions": format!(
                "Wikora: cofre de notas Markdown com links tipados (depends-on, supports, contradicts…). \
                 Você está conectado como agent:{}. Use search e read_note para consultar e list_links para \
                 seguir as relações. propose_write e propose_edit criam propostas que um humano revisa antes \
                 de qualquer mudança no cofre.",
                self.agent.name
            ),
        })
    }

    fn call(&self, params: &Value) -> Result<Value, String> {
        let name = params.get("name").and_then(Value::as_str).ok_or("falta o nome da ferramenta (name)")?;
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
        let text_arg = |key: &str| -> Result<String, String> {
            args.get(key)
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| format!("a ferramenta {name} precisa do argumento “{key}” (texto)"))
        };
        let opt_text = |key: &str| args.get(key).and_then(Value::as_str).map(str::to_string);
        let svc = self.service;
        let a = &self.agent;
        let outcome: Result<String, Error> = match name {
            "search" => {
                let query = text_arg("query")?;
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
                svc.search(a, &query, limit).map(|hits| {
                    if hits.is_empty() {
                        return format!("Nada encontrado para “{query}”.");
                    }
                    let mut out = format!("{} resultado(s) para “{query}”:\n", hits.len());
                    for (i, h) in hits.iter().enumerate() {
                        out.push_str(&format!(
                            "{}. {} — {} (id {})\n   {}\n",
                            i + 1,
                            h.title,
                            h.path,
                            h.id,
                            h.snippet.trim()
                        ));
                    }
                    out
                })
            }
            "read_note" => {
                let note = text_arg("note")?;
                svc.read_note(a, &note).map(|n| {
                    format!("id: {} | caminho: {} | tipo: {}\n\n{}", n.id, n.path, n.kind, n.content)
                })
            }
            "list_links" | "list_backlinks" => {
                let note = text_arg("note")?;
                let only_back = name == "list_backlinks";
                svc.links(a, &note).map(|l| {
                    let mut out = format!("{} ({})\n", l.title, l.path);
                    if !only_back {
                        out.push_str("Sai para:\n");
                        for x in &l.outgoing {
                            out.push_str(&format!(
                                "  → {} [{}]: {} (id {})\n",
                                x.label, x.rel, x.title, x.id
                            ));
                        }
                        if l.outgoing.is_empty() {
                            out.push_str("  (nenhum link)\n");
                        }
                    }
                    out.push_str("Recebe de:\n");
                    for x in &l.incoming {
                        out.push_str(&format!("  ← {} [{}]: {} (id {})\n", x.label, x.rel, x.title, x.id));
                    }
                    if l.incoming.is_empty() {
                        out.push_str("  (nenhum link)\n");
                    }
                    out
                })
            }
            "propose_write" => {
                let req = NewNote {
                    title: text_arg("title")?,
                    body: opt_text("body").unwrap_or_default(),
                    kind: opt_text("type"),
                    tags: args
                        .get("tags")
                        .and_then(Value::as_array)
                        .map(|t| t.iter().filter_map(Value::as_str).map(str::to_string).collect())
                        .unwrap_or_default(),
                    summary: opt_text("summary").unwrap_or_default(),
                };
                svc.propose_write(a, req).map(|p| proposal_text(&p.id, "criar", &p.path))
            }
            "propose_edit" => {
                let note = text_arg("note")?;
                let body = text_arg("body")?;
                svc.propose_edit(a, &note, &body, &opt_text("summary").unwrap_or_default())
                    .map(|p| proposal_text(&p.id, "editar", &p.path))
            }
            "vault_status" => svc.status(a).map(|s| {
                format!(
                    "Notas: {} · links: {} ({} não resolvidos) · propostas pendentes: {}",
                    s.notes, s.links, s.unresolved, s.pending_proposals
                )
            }),
            other => return Err(format!("ferramenta desconhecida: {other}")),
        };
        Ok(match outcome {
            Ok(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
            Err(e) => json!({ "content": [{ "type": "text", "text": e.to_string() }], "isError": true }),
        })
    }
}

fn proposal_text(id: &str, action: &str, path: &str) -> String {
    format!(
        "Proposta {id} criada ({action} {path}). Ela aguarda revisão humana: nada foi gravado no cofre ainda. \
         A pessoa revisa com `wikora review show {}`.",
        &id[..id.len().min(12)]
    )
}

fn success(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Definição das ferramentas (com JSON Schema dos argumentos).
pub fn tools() -> Value {
    let note_arg = json!({ "type": "string", "description": "Título exato da nota ou o ID (ULID)" });
    json!([
        {
            "name": "search",
            "title": "Buscar no cofre",
            "description": "Busca notas por texto em títulos, tags e conteúdo. Ignora acentos e aceita começo de palavra.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Termos de busca" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Máximo de resultados (padrão 10)" }
                },
                "required": ["query"]
            },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "read_note",
            "title": "Ler nota",
            "description": "Devolve o arquivo completo de uma nota (frontmatter e corpo em Markdown).",
            "inputSchema": { "type": "object", "properties": { "note": note_arg }, "required": ["note"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "list_links",
            "title": "Links de uma nota",
            "description": "Lista os links tipados que saem e que chegam numa nota (depends-on, supports, contradicts…).",
            "inputSchema": { "type": "object", "properties": { "note": note_arg }, "required": ["note"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "list_backlinks",
            "title": "Backlinks",
            "description": "Lista só as notas que apontam para esta nota.",
            "inputSchema": { "type": "object", "properties": { "note": note_arg }, "required": ["note"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "propose_write",
            "title": "Propor nota nova",
            "description": "Propõe criar uma nota. Nada é gravado até um humano aceitar a proposta. Use links tipados no corpo, como [[depends-on::Outra nota]].",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Título da nota (não pode repetir um existente)" },
                    "body": { "type": "string", "description": "Corpo em Markdown" },
                    "type": { "type": "string", "enum": ["note", "person", "project", "decision", "source", "task", "memory"] },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "summary": { "type": "string", "description": "Por que esta nota deve existir (aparece na revisão)" }
                },
                "required": ["title"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false }
        },
        {
            "name": "propose_edit",
            "title": "Propor edição",
            "description": "Propõe trocar o corpo de uma nota existente (o frontmatter é mantido). Nada muda até um humano aceitar.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "note": note_arg,
                    "body": { "type": "string", "description": "Novo corpo completo em Markdown" },
                    "summary": { "type": "string", "description": "O que muda e por quê (aparece na revisão)" }
                },
                "required": ["note", "body"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false }
        },
        {
            "name": "vault_status",
            "title": "Resumo do cofre",
            "description": "Número de notas, links e propostas pendentes.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }
    ])
}

/// Serve MCP pela entrada e saída padrão: uma mensagem JSON por linha.
pub fn serve_stdio(
    session: &McpSession<'_>,
    input: impl BufRead,
    mut output: impl Write,
) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = session.handle_text(&line) {
            output.write_all(response.as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentRegistry, Scope};
    use crate::service::tests::demo_vault;

    fn session_for<'a>(svc: &'a Service, scopes: &[Scope]) -> McpSession<'a> {
        let (agent, _) = AgentRegistry::for_vault(svc.root()).add("claude", scopes, &[]).unwrap();
        McpSession::new(svc, agent)
    }

    fn call(s: &McpSession<'_>, msg: Value) -> Value {
        s.handle(&msg).expect("pedido com id tem resposta")
    }

    #[test]
    fn inicializa_e_lista_ferramentas() {
        let tmp = demo_vault();
        let svc = Service::new(tmp.path());
        let s = session_for(&svc, &[Scope::Read, Scope::Propose]);
        let r = call(
            &s,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"teste","version":"1"}}}),
        );
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r["result"]["serverInfo"]["name"], "wikora");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        let novo = call(
            &s,
            json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2099-01-01"}}),
        );
        assert_eq!(novo["result"]["protocolVersion"], SUPPORTED_VERSIONS[0]);

        assert!(s.handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
        let list = call(&s, json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}));
        let names: Vec<_> =
            list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "search",
                "read_note",
                "list_links",
                "list_backlinks",
                "propose_write",
                "propose_edit",
                "vault_status"
            ]
        );
        assert_eq!(call(&s, json!({"jsonrpc":"2.0","id":"p","method":"ping"}))["result"], json!({}));
    }

    #[test]
    fn ferramentas_respondem_com_texto() {
        let tmp = demo_vault();
        let svc = Service::new(tmp.path());
        let s = session_for(&svc, &[Scope::Read, Scope::Propose]);
        let tool = |name: &str, args: Value| {
            call(
                &s,
                json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":name,"arguments":args}}),
            )["result"]
                .clone()
        };
        let r = tool("search", json!({"query":"conexao agentes"}));
        assert_eq!(r["isError"], false);
        assert!(r["content"][0]["text"].as_str().unwrap().contains("1. Conexão de Agentes"));

        let r = tool("read_note", json!({"note":"Formato de Nota"}));
        assert!(r["content"][0]["text"].as_str().unwrap().contains("Links tipados usam"));

        let r = tool("list_links", json!({"note":"Formato de Nota"}));
        let t = r["content"][0]["text"].as_str().unwrap();
        assert!(
            t.contains("→ parte de [part-of]: Arquitetura do Wikora") && t.contains("← depende de"),
            "{t}"
        );

        let r = tool(
            "propose_write",
            json!({"title":"Nota do agente","body":"Liga a [[Formato de Nota]].","tags":["mcp"],"summary":"teste"}),
        );
        let t = r["content"][0]["text"].as_str().unwrap();
        assert!(t.contains("aguarda revisão humana"), "{t}");
        assert!(!tmp.path().join("notes/nota-do-agente.md").exists());

        let r = tool("read_note", json!({"note":"Não existe"}));
        assert_eq!(r["isError"], true, "erro da ferramenta vem no resultado, não como erro de protocolo");

        let r = tool("vault_status", json!({}));
        assert!(r["content"][0]["text"].as_str().unwrap().contains("propostas pendentes: 1"));
    }

    #[test]
    fn erros_de_protocolo() {
        let tmp = demo_vault();
        let svc = Service::new(tmp.path());
        let s = session_for(&svc, &[Scope::Read]);
        assert_eq!(
            call(&s, json!({"jsonrpc":"2.0","id":1,"method":"nada"}))["error"]["code"],
            METHOD_NOT_FOUND
        );
        let r =
            call(&s, json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"apagar_tudo"}}));
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
        let r = call(
            &s,
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search","arguments":{}}}),
        );
        assert_eq!(r["error"]["code"], INVALID_PARAMS, "argumento obrigatório ausente");
        let parse = s.handle_text("{isto não é json").unwrap();
        assert!(parse.contains(&PARSE_ERROR.to_string()));
        assert!(s.handle(&json!([1, 2])).is_some(), "lote não é aceito");
        let sem_permissao = call(
            &s,
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"propose_write","arguments":{"title":"X"}}}),
        );
        assert_eq!(sem_permissao["result"]["isError"], true);
    }

    #[test]
    fn stdio_responde_uma_linha_por_pedido() {
        let tmp = demo_vault();
        let svc = Service::new(tmp.path());
        let s = session_for(&svc, &[Scope::Read]);
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            "\n"
        );
        let mut out = Vec::new();
        serve_stdio(&s, input.as_bytes(), &mut out).unwrap();
        let lines: Vec<Value> =
            String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[1]["id"], 2);
    }
}
