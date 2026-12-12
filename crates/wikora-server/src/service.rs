//! Operações disponíveis para agentes, com checagem de permissões e registro na auditoria.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use wikora_core::{
    AuditEntry, AuditLog, Author, Note, NoteId, NoteType, ProposalStore, frontmatter, slugify,
};
use wikora_index::{Index, NoteRow};

use crate::agents::{AgentRecord, Scope};
use crate::{Error, Result};

/// Nota lida por um agente.
#[derive(Debug, Clone, Serialize)]
pub struct NoteView {
    pub id: String,
    pub title: String,
    pub path: String,
    pub kind: String,
    pub tags: Vec<String>,
    pub content: String,
}

/// Resultado de busca.
#[derive(Debug, Clone, Serialize)]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub path: String,
    pub snippet: String,
    pub score: f64,
}

/// Uma ponta de link.
#[derive(Debug, Clone, Serialize)]
pub struct LinkView {
    pub rel: String,
    pub label: String,
    pub id: String,
    pub title: String,
}

/// Links de uma nota.
#[derive(Debug, Clone, Serialize)]
pub struct LinksView {
    pub id: String,
    pub title: String,
    pub path: String,
    pub outgoing: Vec<LinkView>,
    pub incoming: Vec<LinkView>,
}

/// Proposta criada por um agente.
#[derive(Debug, Clone, Serialize)]
pub struct ProposalView {
    pub id: String,
    pub kind: String,
    pub path: String,
    pub title: String,
}

/// Resumo do cofre.
#[derive(Debug, Clone, Serialize)]
pub struct StatusView {
    pub notes: usize,
    pub links: usize,
    pub unresolved: usize,
    pub pending_proposals: usize,
}

/// Pedido de nota nova.
#[derive(Debug, Clone, Default)]
pub struct NewNote {
    pub title: String,
    pub body: String,
    pub kind: Option<String>,
    pub tags: Vec<String>,
    pub summary: String,
}

/// As operações de um cofre para agentes.
#[derive(Debug, Clone)]
pub struct Service {
    root: PathBuf,
}

impl Service {
    pub fn new(vault_root: impl AsRef<Path>) -> Self {
        Service { root: vault_root.as_ref().to_path_buf() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Busca de texto, só nas pastas liberadas para o agente.
    pub fn search(&self, agent: &AgentRecord, query: &str, limit: usize) -> Result<Vec<SearchResult>> {
        self.run(agent, "search", &format!("busca: {query}"), || {
            require(agent, Scope::Read)?;
            let limit = limit.clamp(1, 50);
            let hits = self.index()?.search(query, limit * 3 + 10)?;
            Ok(hits
                .into_iter()
                .filter(|h| agent.allows_path(&h.path))
                .take(limit)
                .map(|h| SearchResult {
                    id: h.id,
                    title: h.title,
                    path: h.path,
                    snippet: h.snippet,
                    score: h.score,
                })
                .collect())
        })
    }

    /// Conteúdo completo de uma nota (por título ou ID).
    pub fn read_note(&self, agent: &AgentRecord, ident: &str) -> Result<NoteView> {
        self.run(agent, "read_note", ident, || {
            require(agent, Scope::Read)?;
            let row = self.find(agent, ident)?;
            let abs = self.root.join(&row.path);
            let content = fs::read_to_string(&abs).map_err(|e| Error::io(&abs, e))?;
            Ok(NoteView {
                id: row.id,
                title: row.title,
                path: row.path,
                kind: row.kind,
                tags: row.tags,
                content,
            })
        })
    }

    /// Links que saem e que chegam numa nota.
    pub fn links(&self, agent: &AgentRecord, ident: &str) -> Result<LinksView> {
        self.run(agent, "list_links", ident, || {
            require(agent, Scope::Read)?;
            let index = self.index()?;
            let row = find_in(&index, agent, ident)?;
            let view = |rows: Vec<wikora_index::LinkRow>| -> Result<Vec<LinkView>> {
                let mut out = Vec::new();
                for l in rows {
                    let visible = index.get(&l.other_id)?.is_some_and(|n| agent.allows_path(&n.path));
                    if visible {
                        out.push(LinkView {
                            rel: l.rel.as_str().to_string(),
                            label: l.rel.label_pt().to_string(),
                            id: l.other_id,
                            title: l.other_title,
                        });
                    }
                }
                Ok(out)
            };
            Ok(LinksView {
                outgoing: view(index.outgoing(&row.id)?)?,
                incoming: view(index.backlinks(&row.id)?)?,
                id: row.id,
                title: row.title,
                path: row.path,
            })
        })
    }

    /// Propõe uma nota nova. Nada é gravado até um humano aceitar.
    pub fn propose_write(&self, agent: &AgentRecord, req: NewNote) -> Result<ProposalView> {
        self.run(agent, "propose_write", &req.title, || {
            require(agent, Scope::Propose)?;
            let title = req.title.trim();
            if title.is_empty() {
                return Err(Error::Invalid("o título não pode ser vazio".into()));
            }
            let kind: NoteType = req.kind.as_deref().unwrap_or("note").parse()?;
            let author = Author::agent(&agent.name);
            let body = if req.body.trim().is_empty() { format!("# {title}\n\n") } else { req.body.clone() };
            let mut note = Note::new(title, kind, author.clone(), body);
            note.meta.tags =
                req.tags.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
            let store = ProposalStore::for_vault(&self.root);
            let dir = agent.paths.first().map(String::as_str).unwrap_or("notes");
            let path = store.free_note_path(dir, &slugify(title))?;
            if !agent.allows_path(&path) {
                return Err(Error::Forbidden(format!("o agente não pode criar notas em {path}")));
            }
            let p = store.propose_create(&author, &req.summary, &path, &note.render()?)?;
            Ok(ProposalView { title: title.to_string(), id: p.id, kind: "create".into(), path })
        })
    }

    /// Propõe trocar o corpo de uma nota (o frontmatter é mantido).
    pub fn propose_edit(
        &self,
        agent: &AgentRecord,
        ident: &str,
        body: &str,
        summary: &str,
    ) -> Result<ProposalView> {
        self.run(agent, "propose_edit", ident, || {
            require(agent, Scope::Propose)?;
            if body.trim().is_empty() {
                return Err(Error::Invalid("o novo corpo não pode ser vazio".into()));
            }
            let row = self.find(agent, ident)?;
            let abs = self.root.join(&row.path);
            let current = fs::read_to_string(&abs).map_err(|e| Error::io(&abs, e))?;
            let content = frontmatter::replace_body(&current, body)?;
            let id = NoteId::parse(&row.id)?;
            let store = ProposalStore::for_vault(&self.root);
            let p = store.propose_update(&Author::agent(&agent.name), summary, &id, &content)?;
            Ok(ProposalView { id: p.id, kind: "update".into(), path: row.path, title: row.title })
        })
    }

    /// Contagens do cofre e propostas pendentes.
    pub fn status(&self, agent: &AgentRecord) -> Result<StatusView> {
        self.run(agent, "vault_status", "cofre", || {
            require(agent, Scope::Read)?;
            let s = self.index()?.stats()?;
            let pending = ProposalStore::for_vault(&self.root).pending()?.len();
            Ok(StatusView {
                notes: s.notes,
                links: s.links,
                unresolved: s.unresolved,
                pending_proposals: pending,
            })
        })
    }

    /// Registra uma tentativa de acesso negada (credenciais inválidas).
    pub fn audit_denied(&self, actor: &str, action: &str, detail: &str) {
        let entry = AuditEntry::new(actor, action, "acesso", "denied").detail(detail);
        let _ = AuditLog::for_vault(&self.root).append(&entry);
    }

    fn run<T>(
        &self,
        agent: &AgentRecord,
        action: &str,
        target: &str,
        f: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let result = f();
        let (outcome, detail) = match &result {
            Ok(_) => ("ok", None),
            Err(Error::Forbidden(m)) => ("denied", Some(m.clone())),
            Err(e) => ("error", Some(e.to_string())),
        };
        let mut entry = AuditEntry::new(agent.actor(), action, target, outcome);
        if let Some(d) = detail {
            entry = entry.detail(d);
        }
        AuditLog::for_vault(&self.root).append(&entry)?;
        result
    }

    fn index(&self) -> Result<Index> {
        let mut index = Index::open(&self.root)?;
        index.ensure_fresh(&self.root)?;
        Ok(index)
    }

    fn find(&self, agent: &AgentRecord, ident: &str) -> Result<NoteRow> {
        find_in(&self.index()?, agent, ident)
    }
}

fn require(agent: &AgentRecord, scope: Scope) -> Result<()> {
    if agent.can(scope) {
        Ok(())
    } else {
        Err(Error::Forbidden(format!("o agente “{}” não tem a permissão {}", agent.name, scope.as_str())))
    }
}

fn find_in(index: &Index, agent: &AgentRecord, ident: &str) -> Result<NoteRow> {
    let mut found = index.resolve(ident)?;
    match found.len() {
        0 => Err(Error::NotFound(format!("nenhuma nota com o título ou ID “{ident}”"))),
        1 => {
            let row = found.remove(0);
            if agent.allows_path(&row.path) {
                Ok(row)
            } else {
                Err(Error::Forbidden(format!("a nota “{}” está fora das pastas liberadas", row.title)))
            }
        }
        n => Err(Error::Invalid(format!(
            "há {n} notas com o título “{ident}”; use o ID: {}",
            found.iter().map(|r| r.id.as_str()).collect::<Vec<_>>().join(", ")
        ))),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::agents::AgentRegistry;

    pub(crate) fn copy_dir(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for e in fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let dest = to.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                copy_dir(&e.path(), &dest);
            } else {
                fs::copy(e.path(), dest).unwrap();
            }
        }
    }

    /// Cópia do cofre de exemplo, já com a pasta `.wikora/`.
    pub(crate) fn demo_vault() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/cofre-demo"), tmp.path());
        fs::create_dir_all(tmp.path().join(".wikora")).unwrap();
        tmp
    }

    fn agent(root: &Path, name: &str, scopes: &[Scope], paths: &[&str]) -> AgentRecord {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        AgentRegistry::for_vault(root).add(name, scopes, &paths).unwrap().0
    }

    #[test]
    fn busca_le_e_mostra_links() {
        let tmp = demo_vault();
        let svc = Service::new(tmp.path());
        let bot = agent(tmp.path(), "bot", &[Scope::Read], &[]);
        let hits = svc.search(&bot, "conexao", 5).unwrap();
        assert_eq!(hits[0].title, "Conexão de Agentes");
        let note = svc.read_note(&bot, "conexão de agentes").unwrap();
        assert!(note.content.contains("URL HTTPS"));
        let links = svc.links(&bot, "Formato de Nota").unwrap();
        assert_eq!(links.incoming.len(), 2);
        assert_eq!(links.outgoing[0].label, "parte de");
        assert_eq!(svc.status(&bot).unwrap().notes, 6);
    }

    #[test]
    fn permissoes_sao_respeitadas_e_auditadas() {
        let tmp = demo_vault();
        let svc = Service::new(tmp.path());
        let reader = agent(tmp.path(), "leitor", &[Scope::Read], &[]);
        let err =
            svc.propose_write(&reader, NewNote { title: "X".into(), ..Default::default() }).unwrap_err();
        assert!(matches!(err, Error::Forbidden(_)), "{err}");
        let writer = agent(tmp.path(), "escritor", &[Scope::Propose], &[]);
        assert!(matches!(svc.search(&writer, "x", 5), Err(Error::Forbidden(_))));

        let log = AuditLog::for_vault(tmp.path()).recent(10).unwrap();
        assert_eq!(log[0].result, "denied");
        assert_eq!(log[0].actor, "agent:escritor");
        assert!(log.iter().any(|e| e.action == "propose_write" && e.result == "denied"));
    }

    #[test]
    fn pastas_liberadas_filtram_tudo() {
        let tmp = demo_vault();
        fs::create_dir_all(tmp.path().join("notes/projetos")).unwrap();
        let svc = Service::new(tmp.path());
        let restrito = agent(tmp.path(), "restrito", &[Scope::Read, Scope::Propose], &["notes/projetos"]);
        assert!(svc.search(&restrito, "conexao", 5).unwrap().is_empty());
        assert!(matches!(svc.read_note(&restrito, "Conexão de Agentes"), Err(Error::Forbidden(_))));
        let p = svc
            .propose_write(&restrito, NewNote { title: "Plano do projeto".into(), ..Default::default() })
            .unwrap();
        assert_eq!(p.path, "notes/projetos/plano-do-projeto.md", "a nota nova vai para a pasta liberada");
    }

    #[test]
    fn propostas_de_agente_vao_para_a_revisao() {
        let tmp = demo_vault();
        let svc = Service::new(tmp.path());
        let bot = agent(tmp.path(), "bot", &[Scope::Read, Scope::Propose], &[]);
        let p = svc
            .propose_write(
                &bot,
                NewNote {
                    title: "Resumo do protocolo".into(),
                    body: "Ver [[Conexão de Agentes]].".into(),
                    tags: vec!["mcp".into()],
                    summary: "resume a conexão".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(p.kind, "create");
        assert!(!tmp.path().join(&p.path).exists());
        let e = svc
            .propose_edit(&bot, "Ideias soltas", "Ideia nova com [[Formato de Nota]].", "liga a nota")
            .unwrap();
        assert_eq!(e.kind, "update");
        let pending = ProposalStore::for_vault(tmp.path()).pending().unwrap();
        assert_eq!(pending.len(), 2);
        assert!(pending.iter().all(|p| p.actor == "agent:bot"));
        assert!(svc.propose_edit(&bot, "Nada disso", "x", "").is_err());
        assert!(
            svc.propose_write(&bot, NewNote { title: "Formato de Nota".into(), ..Default::default() })
                .is_err()
        );
    }
}
