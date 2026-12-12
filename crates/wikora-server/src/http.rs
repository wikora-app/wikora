//! API HTTP local (`wikora serve`).
//!
//! | Rota | O que faz |
//! |---|---|
//! | `GET /v1/health` | servidor no ar (sem autenticação) |
//! | `GET /v1/whoami` | confere as credenciais e devolve o agente e as permissões |
//! | `POST /v1/mcp` | MCP (JSON-RPC) |
//! | `GET /v1/search?q=…&limit=…` | busca |
//! | `GET /v1/notes/<título ou ID>` | lê uma nota |
//!
//! Autenticação: `Authorization: Bearer wk_live_…` e `X-Agent-Id: agt_…`. A chave nunca vai na
//! URL. Pedidos de páginas de outros sites (cabeçalho `Origin` que não seja local) são recusados.

use std::io::Read;
use std::net::SocketAddr;
use std::path::Path;

use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::agents::{AgentRecord, AgentRegistry};
use crate::mcp::McpSession;
use crate::service::Service;
use crate::{Error, Result, VERSION};

/// Tamanho máximo do corpo de um pedido.
pub const MAX_BODY: usize = 1024 * 1024;

/// Servidor HTTP de um cofre.
pub struct HttpServer {
    server: Server,
    service: Service,
    registry: AgentRegistry,
}

impl HttpServer {
    /// Abre o servidor no endereço `host:porta` (porta 0 escolhe uma livre).
    pub fn bind(vault_root: impl AsRef<Path>, addr: &str) -> Result<Self> {
        let server =
            Server::http(addr).map_err(|e| Error::Internal(format!("não consegui abrir {addr}: {e}")))?;
        let root = vault_root.as_ref();
        Ok(HttpServer { server, service: Service::new(root), registry: AgentRegistry::for_vault(root) })
    }

    /// Endereço em que o servidor está ouvindo.
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.server.server_addr().to_ip()
    }

    /// Atende pedidos até o processo terminar.
    pub fn run(&self) {
        for req in self.server.incoming_requests() {
            self.handle(req);
        }
    }

    fn handle(&self, mut req: Request) {
        let (status, body) = self.route(&mut req);
        let mut resp = Response::from_string(body.clone().unwrap_or_default()).with_status_code(status);
        if body.is_some() {
            resp = resp.with_header(
                Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..])
                    .expect("cabeçalho fixo é válido"),
            );
        }
        let _ = req.respond(resp);
    }

    fn route(&self, req: &mut Request) -> (u16, Option<String>) {
        if let Some(origin) = header(req, "Origin") {
            if !origin_is_local(&origin) {
                return reply(403, json!({ "error": "origem não permitida" }));
            }
        }
        let url = req.url().to_string();
        let (path, query) = url.split_once('?').unwrap_or((url.as_str(), ""));
        let method = req.method().clone();

        if path == "/v1/health" {
            return match method {
                Method::Get => reply(200, json!({ "status": "ok", "name": "wikora", "version": VERSION })),
                _ => reply(405, json!({ "error": "use GET" })),
            };
        }
        let known = ["/v1/whoami", "/v1/mcp", "/v1/search"].contains(&path) || path.starts_with("/v1/notes/");
        if !known {
            return reply(404, json!({ "error": "rota desconhecida" }));
        }
        let agent = match self.authenticate(req, path) {
            Ok(a) => a,
            Err(resp) => return resp,
        };

        match (method, path) {
            (Method::Get, "/v1/whoami") => reply(
                200,
                json!({
                    "agent": {
                        "id": agent.id,
                        "name": agent.name,
                        "actor": agent.actor(),
                        "scopes": agent.scopes.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                        "paths": agent.paths,
                    },
                    "server": { "name": "wikora", "version": VERSION },
                }),
            ),
            (Method::Post, "/v1/mcp") => {
                let body = match read_body(req) {
                    Ok(b) => b,
                    Err(resp) => return resp,
                };
                match McpSession::new(&self.service, agent).handle_text(&body) {
                    Some(text) => (200, Some(text)),
                    None => (202, None),
                }
            }
            (_, "/v1/mcp") => reply(405, json!({ "error": "use POST com uma mensagem JSON-RPC" })),
            (Method::Get, "/v1/search") => {
                let params = parse_query(query);
                let q = params.iter().find(|(k, _)| k == "q").map(|(_, v)| v.as_str()).unwrap_or("");
                let limit =
                    params.iter().find(|(k, _)| k == "limit").and_then(|(_, v)| v.parse().ok()).unwrap_or(10);
                match self.service.search(&agent, q, limit) {
                    Ok(hits) => reply(200, json!({ "query": q, "results": hits })),
                    Err(e) => error_reply(&e),
                }
            }
            (Method::Get, p) if p.starts_with("/v1/notes/") => {
                let ident = percent_decode(&p["/v1/notes/".len()..], false);
                match self.service.read_note(&agent, &ident) {
                    Ok(note) => reply(200, json!(note)),
                    Err(e) => error_reply(&e),
                }
            }
            _ => reply(405, json!({ "error": "método não permitido nesta rota" })),
        }
    }

    fn authenticate(
        &self,
        req: &Request,
        path: &str,
    ) -> std::result::Result<AgentRecord, (u16, Option<String>)> {
        let agent_id = header(req, "X-Agent-Id").unwrap_or_default();
        let key = header(req, "Authorization")
            .and_then(|v| {
                let (scheme, token) = v.trim().split_once(' ')?;
                scheme.eq_ignore_ascii_case("bearer").then(|| token.trim().to_string())
            })
            .unwrap_or_default();
        self.registry.authenticate(&agent_id, &key).map_err(|failure| {
            let actor = if agent_id.is_empty() { "desconhecido".to_string() } else { agent_id.clone() };
            self.service.audit_denied(&actor, &format!("http {path}"), failure.detail());
            reply(401, json!({ "error": "credenciais inválidas ou revogadas" }))
        })
    }
}

/// `true` se o endereço só aceita conexões deste computador.
pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost") || h.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn origin_is_local(origin: &str) -> bool {
    let rest = origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://")).unwrap_or("");
    let authority = rest.split('/').next().unwrap_or("");
    let host = if authority.starts_with('[') {
        authority.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    !host.is_empty() && is_loopback_host(&host)
}

fn header(req: &Request, name: &'static str) -> Option<String> {
    req.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string())
}

fn read_body(req: &mut Request) -> std::result::Result<String, (u16, Option<String>)> {
    let mut buf = Vec::new();
    let read = req.as_reader().take(MAX_BODY as u64 + 1).read_to_end(&mut buf);
    if read.is_err() {
        return Err(reply(400, json!({ "error": "não consegui ler o corpo do pedido" })));
    }
    if buf.len() > MAX_BODY {
        return Err(reply(413, json!({ "error": "pedido grande demais (limite de 1 MB)" })));
    }
    String::from_utf8(buf).map_err(|_| reply(400, json!({ "error": "o corpo precisa estar em UTF-8" })))
}

fn reply(status: u16, body: Value) -> (u16, Option<String>) {
    (status, Some(body.to_string()))
}

fn error_reply(e: &Error) -> (u16, Option<String>) {
    let status = match e {
        Error::Forbidden(_) => 403,
        Error::NotFound(_) => 404,
        Error::Invalid(_) => 400,
        _ => 500,
    };
    reply(status, json!({ "error": e.to_string() }))
}

fn parse_query(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (percent_decode(k, true), percent_decode(v, true))
        })
        .collect()
}

fn percent_decode(s: &str, plus_is_space: bool) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' if plus_is_space => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Scope;
    use crate::service::tests::demo_vault;
    use std::io::Write;
    use std::net::TcpStream;

    fn start(root: &Path) -> SocketAddr {
        let server = HttpServer::bind(root, "127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();
        std::thread::spawn(move || server.run());
        addr
    }

    fn request(
        addr: SocketAddr,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        s.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        let status = resp.split_whitespace().nth(1).unwrap().parse().unwrap();
        let body = resp.split_once("\r\n\r\n").map(|x| x.1.to_string()).unwrap_or_default();
        (status, body)
    }

    struct Env {
        _tmp: tempfile::TempDir,
        root: std::path::PathBuf,
        addr: SocketAddr,
        id: String,
        key: String,
    }

    fn env() -> Env {
        let tmp = demo_vault();
        let root = tmp.path().to_path_buf();
        let (agent, key) =
            AgentRegistry::for_vault(&root).add("claude", &[Scope::Read, Scope::Propose], &[]).unwrap();
        let addr = start(&root);
        Env { _tmp: tmp, root, addr, id: agent.id, key }
    }

    impl Env {
        fn auth(&self) -> Vec<(&'static str, String)> {
            vec![("Authorization", format!("Bearer {}", self.key)), ("X-Agent-Id", self.id.clone())]
        }
        fn get(&self, path: &str) -> (u16, Value) {
            let h = self.auth();
            let h: Vec<(&str, &str)> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let (s, b) = request(self.addr, "GET", path, &h, "");
            (s, serde_json::from_str(&b).unwrap_or(Value::Null))
        }
        fn post_mcp(&self, body: &str) -> (u16, String) {
            let h = self.auth();
            let mut h: Vec<(&str, &str)> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
            h.push(("Content-Type", "application/json"));
            request(self.addr, "POST", "/v1/mcp", &h, body)
        }
    }

    #[test]
    fn saude_nao_precisa_de_chave_e_o_resto_precisa() {
        let e = env();
        let (s, b) = request(e.addr, "GET", "/v1/health", &[], "");
        assert_eq!(s, 200, "{b}");
        assert!(b.contains("\"ok\""));
        let (s, _) = request(e.addr, "GET", "/v1/whoami", &[], "");
        assert_eq!(s, 401);
        let (s, _) = request(
            e.addr,
            "GET",
            "/v1/whoami",
            &[("Authorization", "Bearer wk_live_errada"), ("X-Agent-Id", &e.id)],
            "",
        );
        assert_eq!(s, 401);
        let log = wikora_core::AuditLog::for_vault(&e.root).recent(1).unwrap();
        assert_eq!((log[0].result.as_str(), log[0].detail.as_deref()), ("denied", Some("chave incorreta")));

        let (s, who) = e.get("/v1/whoami");
        assert_eq!(s, 200);
        assert_eq!(who["agent"]["name"], "claude");
        assert_eq!(who["agent"]["scopes"], json!(["read", "propose"]));
    }

    #[test]
    fn mcp_por_http() {
        let e = env();
        let (s, b) = e.post_mcp(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        );
        assert_eq!(s, 200, "{b}");
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["result"]["serverInfo"]["name"], "wikora");
        let (s, b) = e.post_mcp(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert_eq!((s, b.as_str()), (202, ""));
        let (s, b) = e.post_mcp(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search","arguments":{"query":"licenca"}}}"#);
        assert_eq!(s, 200);
        assert!(b.contains("Licença permissiva"), "{b}");
        let (s, _) = e.get("/v1/mcp");
        assert_eq!(s, 405);
    }

    #[test]
    fn busca_e_leitura_por_rest() {
        let e = env();
        let (s, v) = e.get("/v1/search?q=conex%C3%A3o+agentes&limit=3");
        assert_eq!(s, 200);
        assert_eq!(v["results"][0]["title"], "Conexão de Agentes");
        let id = v["results"][0]["id"].as_str().unwrap().to_string();
        let (s, n) = e.get(&format!("/v1/notes/{id}"));
        assert_eq!(s, 200);
        assert!(n["content"].as_str().unwrap().contains("URL HTTPS"));
        let (s, n) = e.get("/v1/notes/Formato%20de%20Nota");
        assert_eq!((s, n["title"].as_str()), (200, Some("Formato de Nota")));
        let (s, _) = e.get("/v1/notes/Nada");
        assert_eq!(s, 404);
        let (s, _) = e.get("/v1/rota-que-nao-existe");
        assert_eq!(s, 404);
    }

    #[test]
    fn protecoes_de_origem_e_tamanho() {
        let e = env();
        let auth = e.auth();
        let mut h: Vec<(&str, &str)> = auth.iter().map(|(k, v)| (*k, v.as_str())).collect();
        h.push(("Origin", "https://site-malicioso.example"));
        let (s, _) = request(e.addr, "GET", "/v1/whoami", &h, "");
        assert_eq!(s, 403);
        h.pop();
        h.push(("Origin", "http://localhost:3000"));
        let (s, _) = request(e.addr, "GET", "/v1/whoami", &h, "");
        assert_eq!(s, 200);
        h.pop();
        let big = "x".repeat(MAX_BODY + 10);
        let (s, _) = request(e.addr, "POST", "/v1/mcp", &h, &big);
        assert_eq!(s, 413);
    }

    #[test]
    fn enderecos_locais_e_decodificacao() {
        assert!(is_loopback_host("127.0.0.1") && is_loopback_host("localhost") && is_loopback_host("[::1]"));
        assert!(!is_loopback_host("0.0.0.0") && !is_loopback_host("192.168.0.10"));
        assert!(origin_is_local("http://127.0.0.1:8765") && !origin_is_local("http://127.0.0.1.evil.com"));
        assert!(!origin_is_local("null"));
        assert_eq!(percent_decode("a%20b+c%C3%A7", true), "a b cç");
        assert_eq!(percent_decode("100%", false), "100%");
        assert_eq!(percent_decode("%zz", false), "%zz");
    }
}
