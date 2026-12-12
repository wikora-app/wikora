//! Cofre: uma pasta de notas, o grafo de links e a checagem de saúde (lint).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::error::{Error, Result};
use crate::id::NoteId;
use crate::link::{LinkTarget, RelType};
use crate::note::{Note, Status};

/// Nota carregada de um arquivo, com o caminho relativo à raiz do cofre.
#[derive(Debug, Clone)]
pub struct VaultNote {
    pub path: PathBuf,
    pub note: Note,
}

/// Arquivo que não pôde ser lido como nota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadIssue {
    pub path: PathBuf,
    pub message: String,
}

/// Um cofre carregado em memória.
#[derive(Debug, Default)]
pub struct Vault {
    pub root: PathBuf,
    pub notes: Vec<VaultNote>,
    /// Arquivos `.md` com frontmatter inválido.
    pub issues: Vec<LoadIssue>,
    /// Arquivos `.md` sem frontmatter (ex.: `index.md`, `log.md`), ignorados.
    pub skipped: Vec<PathBuf>,
}

/// Aresta do grafo: `from` aponta para `to` com a relação `rel`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Edge {
    pub from: NoteId,
    pub to: NoteId,
    pub rel: RelType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnresolvedKind {
    /// Nenhuma nota com esse título ou ID.
    Missing,
    /// Vários títulos iguais: o link é ambíguo.
    Ambiguous(Vec<NoteId>),
}

/// Link que não pôde ser resolvido para uma nota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unresolved {
    pub from: NoteId,
    pub target: LinkTarget,
    pub rel: RelType,
    pub kind: UnresolvedKind,
}

/// Grafo de links resolvidos de um cofre.
#[derive(Debug, Default)]
pub struct Graph {
    pub edges: Vec<Edge>,
    pub unresolved: Vec<Unresolved>,
}

impl Graph {
    pub fn outgoing<'a>(&'a self, id: &'a NoteId) -> impl Iterator<Item = &'a Edge> + 'a {
        self.edges.iter().filter(move |e| &e.from == id)
    }
    pub fn incoming<'a>(&'a self, id: &'a NoteId) -> impl Iterator<Item = &'a Edge> + 'a {
        self.edges.iter().filter(move |e| &e.to == id)
    }
    /// Número de conexões (entrando ou saindo).
    pub fn degree(&self, id: &NoteId) -> usize {
        self.edges.iter().filter(|e| &e.from == id || &e.to == id).count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// Problema (ou observação) encontrado pelo lint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    pub path: Option<PathBuf>,
    pub note: Option<NoteId>,
}

const IGNORED_DIRS: [&str; 3] = ["raw", "target", "node_modules"];

impl Vault {
    /// Lê todas as notas `.md` de uma pasta (recursivamente).
    ///
    /// Ignora pastas ocultas (`.wikora`, `.git`), `raw/` (material bruto), links simbólicos
    /// e arquivos sem frontmatter.
    pub fn open(root: impl AsRef<Path>) -> Result<Vault> {
        let root = root.as_ref();
        let mut vault = Vault { root: root.to_path_buf(), ..Vault::default() };
        for file in list_note_files(root)? {
            let rel = file.path;
            let text = match fs::read_to_string(root.join(&rel)) {
                Ok(t) => t,
                Err(e) => {
                    vault.issues.push(LoadIssue {
                        path: rel,
                        message: format!("não foi possível ler o arquivo: {e}"),
                    });
                    continue;
                }
            };
            match Note::parse(&text) {
                Ok(note) => vault.notes.push(VaultNote { path: rel, note }),
                Err(Error::MissingFrontmatter) => vault.skipped.push(rel),
                Err(e) => vault.issues.push(LoadIssue { path: rel, message: e.to_string() }),
            }
        }
        vault.notes.sort_by(|a, b| a.path.cmp(&b.path));
        vault.issues.sort_by(|a, b| a.path.cmp(&b.path));
        vault.skipped.sort();
        Ok(vault)
    }

    /// Monta um cofre em memória (útil em testes).
    pub fn from_notes(notes: Vec<VaultNote>) -> Vault {
        Vault { notes, ..Vault::default() }
    }

    pub fn get(&self, id: &NoteId) -> Option<&VaultNote> {
        self.notes.iter().find(|n| &n.note.meta.id == id)
    }

    /// Resolve os links de todas as notas.
    pub fn graph(&self) -> Graph {
        let mut by_id: HashSet<&NoteId> = HashSet::new();
        let mut by_title: HashMap<String, Vec<&NoteId>> = HashMap::new();
        for n in &self.notes {
            by_id.insert(&n.note.meta.id);
            by_title.entry(n.note.meta.title.to_lowercase()).or_default().push(&n.note.meta.id);
        }
        let mut graph = Graph::default();
        let mut seen: HashSet<Edge> = HashSet::new();
        for n in &self.notes {
            let from = &n.note.meta.id;
            for link in n.note.links() {
                let resolved: std::result::Result<NoteId, UnresolvedKind> = match &link.target {
                    LinkTarget::Id(id) if by_id.contains(id) => Ok(id.clone()),
                    LinkTarget::Id(_) => Err(UnresolvedKind::Missing),
                    LinkTarget::Title(t) => match by_title.get(&t.to_lowercase()).map(Vec::as_slice) {
                        Some([one]) => Ok((*one).clone()),
                        Some(many) if many.len() > 1 => {
                            Err(UnresolvedKind::Ambiguous(many.iter().map(|i| (*i).clone()).collect()))
                        }
                        _ => Err(UnresolvedKind::Missing),
                    },
                };
                match resolved {
                    Ok(to) if &to == from => {}
                    Ok(to) => {
                        let edge = Edge { from: from.clone(), to, rel: link.rel };
                        if seen.insert(edge.clone()) {
                            graph.edges.push(edge);
                        }
                    }
                    Err(kind) => graph.unresolved.push(Unresolved {
                        from: from.clone(),
                        target: link.target.clone(),
                        rel: link.rel,
                        kind,
                    }),
                }
            }
        }
        graph
    }

    /// Verifica a saúde do cofre: erros de leitura, IDs e títulos repetidos, links quebrados,
    /// relações desconhecidas, notas órfãs, contradições declaradas e substituições pendentes.
    pub fn lint(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let path_of = |id: &NoteId| self.get(id).map(|n| n.path.clone());
        let title_of =
            |id: &NoteId| self.get(id).map(|n| n.note.meta.title.clone()).unwrap_or_else(|| id.to_string());

        for i in &self.issues {
            out.push(Diagnostic {
                severity: Severity::Error,
                code: "invalid-note",
                message: i.message.clone(),
                path: Some(i.path.clone()),
                note: None,
            });
        }

        let mut ids: BTreeMap<&NoteId, Vec<&VaultNote>> = BTreeMap::new();
        let mut titles: BTreeMap<String, Vec<&VaultNote>> = BTreeMap::new();
        for n in &self.notes {
            ids.entry(&n.note.meta.id).or_default().push(n);
            titles.entry(n.note.meta.title.to_lowercase()).or_default().push(n);
        }
        for (id, group) in &ids {
            if group.len() > 1 {
                for n in group {
                    out.push(Diagnostic {
                        severity: Severity::Error,
                        code: "duplicate-id",
                        message: format!("o ID {id} aparece em {} notas", group.len()),
                        path: Some(n.path.clone()),
                        note: Some((*id).clone()),
                    });
                }
            }
        }
        for group in titles.values().filter(|g| g.len() > 1) {
            for n in group {
                out.push(Diagnostic {
                    severity: Severity::Warning,
                    code: "duplicate-title",
                    message: format!("o título “{}” é usado por {} notas", n.note.meta.title, group.len()),
                    path: Some(n.path.clone()),
                    note: Some(n.note.meta.id.clone()),
                });
            }
        }

        let graph = self.graph();
        for u in &graph.unresolved {
            let (code, what) = match &u.kind {
                UnresolvedKind::Missing => ("broken-link", "não existe"),
                UnresolvedKind::Ambiguous(_) => ("ambiguous-link", "é ambíguo (vários títulos iguais)"),
            };
            let target = match &u.target {
                LinkTarget::Title(t) => t.clone(),
                LinkTarget::Id(i) => i.to_string(),
            };
            out.push(Diagnostic {
                severity: Severity::Warning,
                code,
                message: format!("o link [[{target}]] em “{}” {what}", title_of(&u.from)),
                path: path_of(&u.from),
                note: Some(u.from.clone()),
            });
        }

        for n in &self.notes {
            for l in n.note.links() {
                if let Some(rel) = &l.unknown_rel {
                    out.push(Diagnostic {
                        severity: Severity::Warning,
                        code: "unknown-relation",
                        message: format!("relação desconhecida “{rel}” em “{}”", n.note.meta.title),
                        path: Some(n.path.clone()),
                        note: Some(n.note.meta.id.clone()),
                    });
                }
            }
            if graph.degree(&n.note.meta.id) == 0 && n.note.meta.status != Status::Archived {
                out.push(Diagnostic {
                    severity: Severity::Info,
                    code: "orphan",
                    message: format!("“{}” não tem links de entrada nem de saída", n.note.meta.title),
                    path: Some(n.path.clone()),
                    note: Some(n.note.meta.id.clone()),
                });
            }
        }

        for e in &graph.edges {
            match e.rel {
                RelType::Contradicts => out.push(Diagnostic {
                    severity: Severity::Info,
                    code: "contradiction",
                    message: format!("“{}” contradiz “{}”", title_of(&e.from), title_of(&e.to)),
                    path: path_of(&e.from),
                    note: Some(e.from.clone()),
                }),
                RelType::Supersedes
                    if self.get(&e.to).is_some_and(|t| t.note.meta.status == Status::Active) =>
                {
                    out.push(Diagnostic {
                        severity: Severity::Info,
                        code: "superseded-still-active",
                        message: format!(
                            "“{}” substitui “{}”, que ainda está ativa (considere arquivar)",
                            title_of(&e.from),
                            title_of(&e.to)
                        ),
                        path: path_of(&e.to),
                        note: Some(e.to.clone()),
                    });
                }
                _ => {}
            }
        }

        out.sort_by(|a, b| {
            (a.severity, &a.path, a.code, &a.message).cmp(&(b.severity, &b.path, b.code, &b.message))
        });
        out
    }
}

/// Arquivo `.md` candidato a nota, com metadados do sistema de arquivos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteFile {
    /// Caminho relativo à raiz do cofre.
    pub path: PathBuf,
    pub size: u64,
    /// Última modificação, em nanossegundos desde 1970 (0 se o sistema não informar).
    pub modified_ns: u128,
}

/// Lista os arquivos `.md` do cofre, com as mesmas regras de [`Vault::open`]: ignora pastas
/// ocultas, `raw/`, `target/`, `node_modules/` e links simbólicos. Não lê o conteúdo, então é
/// barato o bastante para saber se o índice está desatualizado.
pub fn list_note_files(root: impl AsRef<Path>) -> Result<Vec<NoteFile>> {
    let root = root.as_ref();
    let mut out = Vec::new();
    collect(root, root, &mut out)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<NoteFile>) -> Result<()> {
    let io = |path: &Path, source| Error::Io { path: path.to_path_buf(), source };
    let entries: Vec<_> =
        fs::read_dir(dir).map_err(|e| io(dir, e))?.collect::<std::io::Result<_>>().map_err(|e| io(dir, e))?;
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let ft = entry.file_type().map_err(|e| io(&path, e))?;
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if name.starts_with('.') || IGNORED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect(root, &path, out)?;
        } else if path.extension().is_some_and(|e| e == "md") {
            let meta = entry.metadata().map_err(|e| io(&path, e))?;
            let modified_ns = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            out.push(NoteFile {
                path: path.strip_prefix(root).unwrap_or(&path).to_path_buf(),
                size: meta.len(),
                modified_ns,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id_suffix: char, title: &str, body: &str) -> VaultNote {
        note_with(id_suffix, title, "active", body)
    }

    fn note_with(id_suffix: char, title: &str, status: &str, body: &str) -> VaultNote {
        let text = format!(
            "---\nid: 01JH8K3Q7M2X9V4T6B5N0ZRWD{id_suffix}\ntype: note\ntitle: {title}\nstatus: {status}\ncreated: 2026-12-11T14:00:00Z\nauthor: human:teste\n---\n\n{body}\n"
        );
        VaultNote { path: PathBuf::from(format!("{title}.md")), note: Note::parse(&text).unwrap() }
    }

    fn codes(v: &Vault) -> Vec<&'static str> {
        v.lint().iter().map(|d| d.code).collect()
    }

    #[test]
    fn resolve_titulos_sem_diferenciar_maiusculas() {
        let v = Vault::from_notes(vec![note('A', "Alfa", "ver [[beta]]"), note('B', "Beta", "")]);
        let g = v.graph();
        assert_eq!(g.edges.len(), 1);
        assert_eq!(g.edges[0].rel, RelType::Related);
        assert!(g.unresolved.is_empty());
    }

    #[test]
    fn links_tipados_e_por_id() {
        let v = Vault::from_notes(vec![
            note('A', "Alfa", "[[depends-on::Beta]] e [[supports::01JH8K3Q7M2X9V4T6B5N0ZRWDC|o terceiro]]"),
            note('B', "Beta", ""),
            note('C', "Gama", ""),
        ]);
        let g = v.graph();
        let rels: Vec<_> = g.edges.iter().map(|e| e.rel).collect();
        assert_eq!(rels, vec![RelType::DependsOn, RelType::Supports]);
    }

    #[test]
    fn link_quebrado_e_ambiguo() {
        let v = Vault::from_notes(vec![
            note('A', "Alfa", "[[Nada]] [[Dupla]]"),
            note('B', "Dupla", ""),
            VaultNote { path: "outra.md".into(), note: note('C', "Dupla", "").note },
        ]);
        let c = codes(&v);
        assert!(c.contains(&"broken-link"));
        assert!(c.contains(&"ambiguous-link"));
        assert!(c.contains(&"duplicate-title"));
    }

    #[test]
    fn orfa_contradicao_e_substituicao() {
        let v = Vault::from_notes(vec![
            note('A', "Nova", "[[supersedes::Velha]] [[contradicts::Oposta]]"),
            note('B', "Velha", ""),
            note('C', "Oposta", ""),
            note('D', "Solta", ""),
            note_with('E', "Antiga", "archived", ""),
        ]);
        let c = codes(&v);
        assert!(c.contains(&"contradiction"));
        assert!(c.contains(&"superseded-still-active"));
        assert_eq!(
            c.iter().filter(|x| **x == "orphan").count(),
            1,
            "só a nota ativa e solta; a arquivada não conta"
        );
    }

    #[test]
    fn id_repetido_e_erro() {
        let v = Vault::from_notes(vec![note('A', "Um", ""), note('A', "Dois", "")]);
        assert!(v.lint().iter().any(|d| d.code == "duplicate-id" && d.severity == Severity::Error));
    }

    #[test]
    fn links_dentro_de_codigo_nao_contam() {
        let v = Vault::from_notes(vec![note('A', "Alfa", "`[[Nada]]`")]);
        assert!(!codes(&v).contains(&"broken-link"));
    }

    #[test]
    fn grafo_entra_e_sai() {
        let v = Vault::from_notes(vec![note('A', "Alfa", "[[Beta]]"), note('B', "Beta", "")]);
        let g = v.graph();
        let a = NoteId::parse("01JH8K3Q7M2X9V4T6B5N0ZRWDA").unwrap();
        let b = NoteId::parse("01JH8K3Q7M2X9V4T6B5N0ZRWDB").unwrap();
        assert_eq!(g.outgoing(&a).count(), 1);
        assert_eq!(g.incoming(&b).count(), 1);
        assert_eq!(g.degree(&b), 1);
    }
}
