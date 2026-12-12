//! # wikora-index
//!
//! Índice SQLite de um cofre do Wikora: busca de texto (FTS5, sem diferenciar acentos),
//! links tipados e backlinks.
//!
//! O índice é só um cache: pode ser apagado a qualquer momento e é reconstruído a partir dos
//! arquivos `.md`. Ele fica em `<cofre>/.wikora/index.db`.
//!
//! ```
//! use wikora_core::Vault;
//! use wikora_index::Index;
//!
//! # let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cofre-demo");
//! let cofre = Vault::open(&root)?;
//! let mut indice = Index::open_in_memory()?;
//! indice.rebuild(&cofre)?;
//! let achados = indice.search("conexao de agentes", 5)?;
//! assert_eq!(achados[0].title, "Conexão de Agentes");
//! # Ok::<(), wikora_index::IndexError>(())
//! ```

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use wikora_core::{LinkTarget, NoteFile, NoteId, RelType, UnresolvedKind, Vault, list_note_files};

/// Pasta de dados de execução dentro do cofre.
pub const DATA_DIR: &str = ".wikora";
/// Nome do arquivo do índice dentro de [`DATA_DIR`].
pub const INDEX_FILE: &str = "index.db";
const SCHEMA_VERSION: i32 = 1;

/// Erro do índice.
#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("banco de dados do índice: {0}")]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    Core(#[from] wikora_core::Error),
    #[error("erro de E/S em {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, IndexError>;

/// Resultado de uma busca.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub id: String,
    pub path: String,
    pub title: String,
    /// Trecho com os termos encontrados entre `«` e `»` (colchetes confundiriam com links).
    pub snippet: String,
    /// Relevância (maior é melhor).
    pub score: f64,
}

/// Uma nota como está no índice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteRow {
    pub id: String,
    pub path: String,
    pub title: String,
    pub kind: String,
    pub status: String,
    pub author: String,
    pub tags: Vec<String>,
}

/// Um link visto a partir de uma nota: a outra ponta e a relação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRow {
    pub other_id: String,
    pub other_title: String,
    pub rel: RelType,
}

/// Contagens do índice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    pub notes: usize,
    pub links: usize,
    pub unresolved: usize,
}

/// O que [`Index::ensure_fresh`] precisou fazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// Nada mudou nos arquivos desde a última indexação.
    Fresh,
    /// O índice foi reconstruído.
    Rebuilt,
}

/// Índice SQLite de um cofre.
pub struct Index {
    conn: Connection,
}

impl Index {
    /// Abre (ou cria) o índice em `<cofre>/.wikora/index.db`.
    pub fn open(vault_root: impl AsRef<Path>) -> Result<Index> {
        let dir = vault_root.as_ref().join(DATA_DIR);
        std::fs::create_dir_all(&dir).map_err(|e| IndexError::Io { path: dir.clone(), source: e })?;
        Self::open_file(dir.join(INDEX_FILE))
    }

    /// Abre (ou cria) o índice num arquivo específico.
    pub fn open_file(path: impl AsRef<Path>) -> Result<Index> {
        Self::init(Connection::open(path)?)
    }

    /// Índice só em memória (útil em testes).
    pub fn open_in_memory() -> Result<Index> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Index> {
        let version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version != SCHEMA_VERSION {
            conn.execute_batch(SCHEMA)?;
        }
        Ok(Index { conn })
    }

    /// Recria todo o conteúdo do índice a partir de um cofre carregado.
    pub fn rebuild(&mut self, vault: &Vault) -> Result<Stats> {
        let graph = vault.graph();
        let tx = self.conn.transaction()?;
        tx.execute_batch("DELETE FROM notes; DELETE FROM links; DELETE FROM notes_fts;")?;
        {
            let mut ins = tx.prepare(
                "INSERT OR IGNORE INTO notes (id, path, title, title_key, kind, status, author, tags, created, updated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            let mut fts =
                tx.prepare("INSERT INTO notes_fts (id, title, tags, body) VALUES (?1, ?2, ?3, ?4)")?;
            for vn in &vault.notes {
                let m = &vn.note.meta;
                let inserted = ins.execute(params![
                    m.id.as_str(),
                    path_key(&vn.path),
                    m.title,
                    m.title.to_lowercase(),
                    m.kind.as_str(),
                    m.status.as_str(),
                    m.author.to_string(),
                    m.tags.join(","),
                    m.created.as_str(),
                    m.updated.as_ref().map(|t| t.as_str()),
                ])?;
                if inserted == 1 {
                    fts.execute(params![m.id.as_str(), m.title, m.tags.join(" "), vn.note.body])?;
                }
            }
            let mut link =
                tx.prepare("INSERT INTO links (src, dst, rel, target, state) VALUES (?1, ?2, ?3, ?4, ?5)")?;
            for e in &graph.edges {
                link.execute(params![e.from.as_str(), e.to.as_str(), e.rel.as_str(), e.to.as_str(), "ok"])?;
            }
            for u in &graph.unresolved {
                let target = match &u.target {
                    LinkTarget::Title(t) => t.clone(),
                    LinkTarget::Id(i) => i.to_string(),
                };
                let state = match u.kind {
                    UnresolvedKind::Missing => "missing",
                    UnresolvedKind::Ambiguous(_) => "ambiguous",
                };
                link.execute(params![u.from.as_str(), Option::<&str>::None, u.rel.as_str(), target, state])?;
            }
        }
        tx.commit()?;
        self.stats()
    }

    /// Reconstrói o índice só se os arquivos do cofre mudaram desde a última vez
    /// (compara caminho, tamanho e data de modificação; não lê o conteúdo).
    pub fn ensure_fresh(&mut self, vault_root: impl AsRef<Path>) -> Result<Freshness> {
        let root = vault_root.as_ref();
        let fp = fingerprint(&list_note_files(root)?);
        if self.meta("fingerprint")?.as_deref() == Some(fp.as_str()) {
            return Ok(Freshness::Fresh);
        }
        self.rebuild_from_disk(root)?;
        Ok(Freshness::Rebuilt)
    }

    /// Lê o cofre do disco e reconstrói o índice, guardando a impressão digital dos arquivos.
    pub fn rebuild_from_disk(&mut self, vault_root: impl AsRef<Path>) -> Result<Stats> {
        let root = vault_root.as_ref();
        let fp = fingerprint(&list_note_files(root)?);
        let vault = Vault::open(root)?;
        let stats = self.rebuild(&vault)?;
        self.set_meta("fingerprint", &fp)?;
        Ok(stats)
    }

    /// Busca de texto em título, tags e corpo. Ignora acentos e maiúsculas, aceita prefixos
    /// (`licen` encontra "Licença") e exige todos os termos. O título pesa mais que as tags, que
    /// pesam mais que o corpo.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let expr = fts_query(query);
        if expr.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT n.id, n.path, n.title,
                    snippet(notes_fts, -1, '«', '»', '…', 12),
                    bm25(notes_fts, 0.0, 10.0, 4.0, 1.0) AS rank
             FROM notes_fts JOIN notes n ON n.id = notes_fts.id
             WHERE notes_fts MATCH ?1
             ORDER BY rank, n.title
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![expr, limit as i64], |r| {
            Ok(SearchHit {
                id: r.get(0)?,
                path: r.get(1)?,
                title: r.get(2)?,
                snippet: r.get::<_, String>(3)?.replace('\n', " "),
                score: -r.get::<_, f64>(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Todas as notas indexadas, em ordem de caminho.
    pub fn notes(&self) -> Result<Vec<NoteRow>> {
        let mut stmt = self.conn.prepare(&format!("{NOTE_SELECT} ORDER BY path"))?;
        let rows = stmt.query_map([], note_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Nota pelo ID.
    pub fn get(&self, id: &str) -> Result<Option<NoteRow>> {
        let id = NoteId::parse(id).map(|i| i.to_string()).unwrap_or_else(|_| id.to_string());
        Ok(self.conn.query_row(&format!("{NOTE_SELECT} WHERE id = ?1"), params![id], note_row).optional()?)
    }

    /// Encontra notas por ID ou por título (sem diferenciar maiúsculas). Mais de um resultado
    /// significa título repetido.
    pub fn resolve(&self, ident: &str) -> Result<Vec<NoteRow>> {
        if NoteId::looks_like(ident.trim()) {
            return Ok(self.get(ident.trim())?.into_iter().collect());
        }
        let mut stmt = self.conn.prepare(&format!("{NOTE_SELECT} WHERE title_key = ?1 ORDER BY path"))?;
        let rows = stmt.query_map(params![ident.trim().to_lowercase()], note_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Links que chegam na nota (backlinks).
    pub fn backlinks(&self, id: &str) -> Result<Vec<LinkRow>> {
        self.links_query(
            "SELECT l.src, n.title, l.rel FROM links l JOIN notes n ON n.id = l.src
             WHERE l.dst = ?1 AND l.state = 'ok' ORDER BY n.title, l.rel",
            id,
        )
    }

    /// Links que saem da nota.
    pub fn outgoing(&self, id: &str) -> Result<Vec<LinkRow>> {
        self.links_query(
            "SELECT l.dst, n.title, l.rel FROM links l JOIN notes n ON n.id = l.dst
             WHERE l.src = ?1 AND l.state = 'ok' ORDER BY n.title, l.rel",
            id,
        )
    }

    /// Contagem de notas, links resolvidos e links não resolvidos.
    pub fn stats(&self) -> Result<Stats> {
        let count = |sql: &str| -> Result<usize> {
            Ok(self.conn.query_row(sql, [], |r| r.get::<_, i64>(0))? as usize)
        };
        Ok(Stats {
            notes: count("SELECT COUNT(*) FROM notes")?,
            links: count("SELECT COUNT(*) FROM links WHERE state = 'ok'")?,
            unresolved: count("SELECT COUNT(*) FROM links WHERE state <> 'ok'")?,
        })
    }

    fn links_query(&self, sql: &str, id: &str) -> Result<Vec<LinkRow>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![id], |r| {
            let rel: String = r.get(2)?;
            Ok(LinkRow { other_id: r.get(0)?, other_title: r.get(1)?, rel: rel.parse().unwrap_or_default() })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get(0))
            .optional()?)
    }

    fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

const SCHEMA: &str = "
DROP TABLE IF EXISTS meta;
DROP TABLE IF EXISTS notes;
DROP TABLE IF EXISTS links;
DROP TABLE IF EXISTS notes_fts;
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE notes (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    title_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    status TEXT NOT NULL,
    author TEXT NOT NULL,
    tags TEXT NOT NULL,
    created TEXT NOT NULL,
    updated TEXT
);
CREATE INDEX notes_title_key ON notes(title_key);
CREATE TABLE links (src TEXT NOT NULL, dst TEXT, rel TEXT NOT NULL, target TEXT NOT NULL, state TEXT NOT NULL);
CREATE INDEX links_src ON links(src);
CREATE INDEX links_dst ON links(dst);
CREATE VIRTUAL TABLE notes_fts USING fts5(id UNINDEXED, title, tags, body, tokenize = 'unicode61 remove_diacritics 2');
PRAGMA user_version = 1;
";

const NOTE_SELECT: &str = "SELECT id, path, title, kind, status, author, tags FROM notes";

fn note_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<NoteRow> {
    let tags: String = r.get(6)?;
    Ok(NoteRow {
        id: r.get(0)?,
        path: r.get(1)?,
        title: r.get(2)?,
        kind: r.get(3)?,
        status: r.get(4)?,
        author: r.get(5)?,
        tags: tags.split(',').filter(|t| !t.is_empty()).map(str::to_string).collect(),
    })
}

/// Caminho relativo com `/` como separador, igual em qualquer sistema.
fn path_key(p: &Path) -> String {
    p.iter().map(|c| c.to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// Converte o texto digitado numa expressão FTS5 segura: cada palavra vira um prefixo entre
/// aspas, e todas precisam aparecer. Operadores e pontuação digitados são ignorados.
pub fn fts_query(input: &str) -> String {
    input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Impressão digital dos arquivos do cofre (FNV-1a de caminho, tamanho e data de modificação).
pub fn fingerprint(files: &[NoteFile]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for f in files {
        feed(path_key(&f.path).as_bytes());
        feed(&[0]);
        feed(&f.size.to_le_bytes());
        feed(&f.modified_ns.to_le_bytes());
    }
    format!("{}-{h:016x}", files.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn demo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/cofre-demo")
    }

    fn demo_index() -> Index {
        let mut idx = Index::open_in_memory().unwrap();
        idx.rebuild(&Vault::open(demo_root()).unwrap()).unwrap();
        idx
    }

    fn copy_dir(from: &Path, to: &Path) {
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

    #[test]
    fn indexa_o_cofre_de_exemplo() {
        let s = demo_index().stats().unwrap();
        assert_eq!(s, Stats { notes: 6, links: 7, unresolved: 1 });
    }

    #[test]
    fn busca_ignora_acentos_e_maiusculas() {
        let idx = demo_index();
        let hits = idx.search("CONEXAO", 5).unwrap();
        assert_eq!(hits[0].title, "Conexão de Agentes");
        assert!(hits[0].score > 0.0);
    }

    #[test]
    fn busca_por_prefixo_e_com_todos_os_termos() {
        let idx = demo_index();
        assert_eq!(idx.search("licen", 5).unwrap()[0].title, "Licença permissiva (Apache-2.0)");
        assert!(idx.search("licença inexistentexyz", 5).unwrap().is_empty());
    }

    #[test]
    fn titulo_pesa_mais_que_o_corpo() {
        let idx = demo_index();
        let hits = idx.search("formato nota", 5).unwrap();
        assert_eq!(hits[0].title, "Formato de Nota");
        assert!(hits.len() > 1, "outras notas citam o formato no corpo");
    }

    #[test]
    fn busca_mostra_trecho_e_aceita_texto_qualquer() {
        let idx = demo_index();
        let hits = idx.search("clones", 5).unwrap();
        assert!(hits[0].snippet.contains("«clones»"), "{}", hits[0].snippet);
        for q in ["\"aberta", "AND OR NOT", "a*b(c)", "", "   ", "\u{0}"] {
            assert!(idx.search(q, 5).is_ok(), "{q:?}");
        }
        assert!(idx.search("", 5).unwrap().is_empty());
    }

    #[test]
    fn links_de_saida_e_backlinks() {
        let idx = demo_index();
        let formato = &idx.resolve("formato de nota").unwrap()[0];
        let back = idx.backlinks(&formato.id).unwrap();
        let quem: Vec<_> = back.iter().map(|l| (l.other_title.as_str(), l.rel)).collect();
        assert_eq!(
            quem,
            vec![("Arquitetura do Wikora", RelType::DependsOn), ("Conexão de Agentes", RelType::DependsOn)]
        );
        let out = idx.outgoing(&formato.id).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].rel, RelType::PartOf);
    }

    #[test]
    fn lista_todas_as_notas_por_caminho() {
        let notes = demo_index().notes().unwrap();
        assert_eq!(notes.len(), 6);
        assert_eq!(notes[0].path, "notes/arquitetura-do-wikora.md");
    }

    #[test]
    fn resolve_por_titulo_ou_id() {
        let idx = demo_index();
        let by_title = idx.resolve("CONEXÃO DE AGENTES").unwrap();
        assert_eq!(by_title.len(), 1);
        assert_eq!(by_title[0].tags, vec!["mcp", "api"]);
        let by_id = idx.resolve(&by_title[0].id.to_lowercase()).unwrap();
        assert_eq!(by_id[0].title, "Conexão de Agentes");
        assert!(idx.resolve("não existe").unwrap().is_empty());
    }

    #[test]
    fn so_reconstroi_quando_os_arquivos_mudam() {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(&demo_root(), tmp.path());
        let mut idx = Index::open(tmp.path()).unwrap();
        assert_eq!(idx.ensure_fresh(tmp.path()).unwrap(), Freshness::Rebuilt);
        assert_eq!(idx.ensure_fresh(tmp.path()).unwrap(), Freshness::Fresh);
        assert!(tmp.path().join(".wikora/index.db").exists());

        let p = tmp.path().join("notes/ideias-soltas.md");
        let mut text = fs::read_to_string(&p).unwrap();
        text.push_str("\nNova ideia: [[Formato de Nota]].\n");
        fs::write(&p, text).unwrap();
        assert_eq!(idx.ensure_fresh(tmp.path()).unwrap(), Freshness::Rebuilt);
        assert_eq!(idx.stats().unwrap().links, 8);

        let reaberto = Index::open(tmp.path()).unwrap();
        assert_eq!(reaberto.stats().unwrap().notes, 6, "o índice persiste no disco");
    }

    #[test]
    fn esquema_antigo_e_recriado() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("idx.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE velha (x); PRAGMA user_version = 0;").unwrap();
        }
        let mut idx = Index::open_file(&path).unwrap();
        idx.rebuild(&Vault::open(demo_root()).unwrap()).unwrap();
        assert_eq!(idx.stats().unwrap().notes, 6);
    }

    #[test]
    fn expressao_fts_segura() {
        assert_eq!(fts_query("Conexão de-agentes!"), "\"Conexão\"* \"de\"* \"agentes\"*");
        assert_eq!(fts_query("\"* ( )"), "");
    }
}
