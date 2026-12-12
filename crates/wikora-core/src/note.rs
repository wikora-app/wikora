//! Nota: frontmatter tipado + corpo Markdown.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{Error, Result};
use crate::frontmatter;
use crate::id::NoteId;
use crate::link::{Link, LinkSource, LinkTarget, RelType, extract_links};

/// Tipo da nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoteType {
    Note,
    Person,
    Project,
    Decision,
    Source,
    Task,
    Memory,
}

impl NoteType {
    pub const ALL: [NoteType; 7] = [
        NoteType::Note,
        NoteType::Person,
        NoteType::Project,
        NoteType::Decision,
        NoteType::Source,
        NoteType::Task,
        NoteType::Memory,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            NoteType::Note => "note",
            NoteType::Person => "person",
            NoteType::Project => "project",
            NoteType::Decision => "decision",
            NoteType::Source => "source",
            NoteType::Task => "task",
            NoteType::Memory => "memory",
        }
    }
}

impl FromStr for NoteType {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let s = s.trim().to_ascii_lowercase();
        NoteType::ALL.into_iter().find(|k| k.as_str() == s).ok_or(Error::UnknownNoteType(s))
    }
}

/// Situação da nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Draft,
    #[default]
    Active,
    Archived,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Draft => "draft",
            Status::Active => "active",
            Status::Archived => "archived",
        }
    }
}

/// Quem escreveu a nota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuthorKind {
    Human,
    Agent,
}

/// Autor no formato `human:<nome>` ou `agent:<nome>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Author {
    pub kind: AuthorKind,
    pub name: String,
}

impl Author {
    pub fn human(name: impl Into<String>) -> Self {
        Author { kind: AuthorKind::Human, name: name.into() }
    }
    pub fn agent(name: impl Into<String>) -> Self {
        Author { kind: AuthorKind::Agent, name: name.into() }
    }
    pub fn is_agent(&self) -> bool {
        self.kind == AuthorKind::Agent
    }
}

impl fmt::Display for Author {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let k = match self.kind {
            AuthorKind::Human => "human",
            AuthorKind::Agent => "agent",
        };
        write!(f, "{k}:{}", self.name)
    }
}

impl FromStr for Author {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let bad = || Error::InvalidAuthor(s.to_string());
        let (k, name) = s.split_once(':').ok_or_else(bad)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(bad());
        }
        match k.trim() {
            "human" => Ok(Author::human(name)),
            "agent" => Ok(Author::agent(name)),
            _ => Err(bad()),
        }
    }
}

impl Serialize for Author {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Author {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// Data e hora no formato RFC 3339 (ex.: `2026-12-11T14:00:00-03:00`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Timestamp(String);

impl Timestamp {
    pub fn parse(s: &str) -> Result<Self> {
        if valid_rfc3339(s) {
            Ok(Timestamp(s.to_string()))
        } else {
            Err(Error::InvalidTimestamp(s.to_string()))
        }
    }

    /// Agora, em UTC (`...Z`).
    pub fn now() -> Self {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        Self::from_unix(secs)
    }

    pub fn from_unix(secs: u64) -> Self {
        let days = (secs / 86_400) as i64;
        let rem = secs % 86_400;
        let (y, m, d) = civil_from_days(days);
        Timestamp(format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, (rem % 3600) / 60, rem % 60))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Timestamp::parse(&s).map_err(serde::de::Error::custom)
    }
}

// Algoritmo de datas civis de Howard Hinnant (domínio público).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn valid_rfc3339(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 20 {
        return false;
    }
    let digits = |i: usize, n: usize| b.get(i..i + n).is_some_and(|x| x.iter().all(u8::is_ascii_digit));
    if !(digits(0, 4)
        && b[4] == b'-'
        && digits(5, 2)
        && b[7] == b'-'
        && digits(8, 2)
        && b[10] == b'T'
        && digits(11, 2)
        && b[13] == b':'
        && digits(14, 2)
        && b[16] == b':'
        && digits(17, 2))
    {
        return false;
    }
    let num = |i: usize, n: usize| s[i..i + n].parse::<u32>().unwrap_or(99);
    if !(1..=12).contains(&num(5, 2))
        || !(1..=31).contains(&num(8, 2))
        || num(11, 2) > 23
        || num(14, 2) > 59
        || num(17, 2) > 60
    {
        return false;
    }
    let mut i = 19;
    if b[i] == b'.' {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    match b.get(i) {
        Some(b'Z') => i + 1 == b.len(),
        Some(b'+') | Some(b'-') => {
            b.len() == i + 6 && digits(i + 1, 2) && b[i + 3] == b':' && digits(i + 4, 2)
        }
        _ => false,
    }
}

/// Resultado da revisão humana de um conteúdo gerado por IA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Review {
    Pending,
    Accepted,
    Rejected,
}

/// Participação de IA na nota.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiInfo {
    #[serde(default)]
    pub generated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

/// Link declarado em `links:` no frontmatter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredLink {
    #[serde(default)]
    pub rel: RelType,
    /// ID ou título da nota de destino.
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Metadados da nota (frontmatter).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub id: NoteId,
    #[serde(rename = "type")]
    pub kind: NoteType,
    pub title: String,
    #[serde(default)]
    pub status: Status,
    pub created: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<Timestamp>,
    pub author: Author,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<DeclaredLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<AiInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// Campos desconhecidos são preservados (extensível por plugins).
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml_ng::Value>,
}

/// Uma nota completa.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub meta: Meta,
    pub body: String,
}

impl Note {
    /// Cria uma nota nova, com ID gerado e data de criação de agora.
    pub fn new(title: impl Into<String>, kind: NoteType, author: Author, body: impl Into<String>) -> Self {
        let mut body = body.into();
        if !body.is_empty() && !body.starts_with('\n') {
            body.insert(0, '\n');
        }
        Note {
            meta: Meta {
                id: NoteId::new(),
                kind,
                title: title.into(),
                status: Status::default(),
                created: Timestamp::now(),
                updated: None,
                author,
                tags: Vec::new(),
                links: Vec::new(),
                ai: None,
                sources: Vec::new(),
                extra: BTreeMap::new(),
            },
            body,
        }
    }

    /// Lê uma nota a partir do texto de um arquivo `.md`.
    pub fn parse(text: &str) -> Result<Self> {
        let (yaml, body) = frontmatter::split(text)?;
        let meta: Meta = serde_yaml_ng::from_str(yaml)?;
        if meta.title.trim().is_empty() {
            return Err(Error::EmptyTitle);
        }
        Ok(Note { meta, body: body.to_string() })
    }

    /// Gera o texto do arquivo `.md` (frontmatter + corpo).
    pub fn render(&self) -> Result<String> {
        let yaml = serde_yaml_ng::to_string(&self.meta)?;
        let mut out = String::from("---\n");
        out.push_str(&yaml);
        if !yaml.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("---\n");
        if !self.body.is_empty() && !self.body.starts_with('\n') {
            out.push('\n');
        }
        out.push_str(&self.body);
        Ok(out)
    }

    /// Todos os links da nota: os do corpo e os declarados no frontmatter.
    pub fn links(&self) -> Vec<Link> {
        let mut out = extract_links(&self.body);
        out.extend(self.meta.links.iter().map(|d| Link {
            rel: d.rel,
            target: LinkTarget::from_text(&d.to),
            label: d.note.clone(),
            unknown_rel: None,
            source: LinkSource::Frontmatter,
        }));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "---\nid: 01JH8K3Q7M2X9V4T6B5N0ZRWDA\ntype: decision\ntitle: Escolha da stack\nstatus: active\ncreated: 2026-12-11T14:00:00-03:00\nauthor: human:ana\ntags: [arquitetura, decisao]\nlinks:\n  - rel: supports\n    to: 01JH8K3Q7M2X9V4T6B5N0ZRWDB\nai:\n  generated: true\n  model: claude-sonnet-5-5\n  review: accepted\nsources: [raw/tauri.md]\nprioridade: alta\n---\n\nUsaremos [[depends-on::Núcleo em Rust]].\n";

    #[test]
    fn le_nota_completa() {
        let n = Note::parse(SAMPLE).unwrap();
        assert_eq!(n.meta.title, "Escolha da stack");
        assert_eq!(n.meta.kind, NoteType::Decision);
        assert_eq!(n.meta.author, Author::human("ana"));
        assert_eq!(n.meta.tags, vec!["arquitetura", "decisao"]);
        assert_eq!(n.meta.ai.as_ref().unwrap().review, Some(Review::Accepted));
        assert!(n.meta.extra.contains_key("prioridade"));
        let links = n.links();
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].rel, RelType::DependsOn);
        assert_eq!(links[1].source, LinkSource::Frontmatter);
    }

    #[test]
    fn ida_e_volta_preserva_o_conteudo() {
        let n = Note::parse(SAMPLE).unwrap();
        let again = Note::parse(&n.render().unwrap()).unwrap();
        assert_eq!(n, again);
    }

    #[test]
    fn campos_obrigatorios() {
        let sem_titulo = SAMPLE.replace("title: Escolha da stack\n", "");
        assert!(matches!(Note::parse(&sem_titulo), Err(Error::Yaml(_))));
        let vazio = SAMPLE.replace("title: Escolha da stack", "title: \"  \"");
        assert!(matches!(Note::parse(&vazio), Err(Error::EmptyTitle)));
    }

    #[test]
    fn valores_invalidos_sao_recusados() {
        for (de, para) in [
            ("author: human:ana", "author: ana"),
            ("id: 01JH8K3Q7M2X9V4T6B5N0ZRWDA", "id: nao-e-ulid"),
            ("created: 2026-12-11T14:00:00-03:00", "created: ontem"),
            ("type: decision", "type: invento"),
        ] {
            assert!(Note::parse(&SAMPLE.replace(de, para)).is_err(), "{para}");
        }
    }

    #[test]
    fn tipos_de_nota_ida_e_volta() {
        for k in NoteType::ALL {
            assert_eq!(k.as_str().parse::<NoteType>().unwrap(), k);
        }
        assert!("invento".parse::<NoteType>().is_err());
        assert_eq!(Status::Archived.as_str(), "archived");
    }

    #[test]
    fn status_padrao_e_ativa() {
        let t = SAMPLE.replace("status: active\n", "");
        assert_eq!(Note::parse(&t).unwrap().meta.status, Status::Active);
    }

    #[test]
    fn nota_nova_gera_arquivo_valido() {
        let mut n = Note::new("Ideia", NoteType::Note, Author::agent("wikorabot"), "Texto com [[Outra]].");
        n.meta.tags.push("rascunho".into());
        let text = n.render().unwrap();
        assert!(text.starts_with("---\n"));
        let back = Note::parse(&text).unwrap();
        assert_eq!(back.meta.title, "Ideia");
        assert!(back.meta.author.is_agent());
        assert_eq!(back.links().len(), 1);
    }

    #[test]
    fn datas_rfc3339() {
        for ok in ["2026-12-11T14:00:00Z", "2026-12-11T14:00:00.123-03:00", "2024-02-29T00:00:00+00:00"] {
            assert!(Timestamp::parse(ok).is_ok(), "{ok}");
        }
        for bad in [
            "2026-13-11T14:00:00Z",
            "2026-12-11 14:00:00Z",
            "2026-12-11T25:00:00Z",
            "2026-12-11T14:00:00",
            "2026-12-11T14:00:00-0300",
            "",
        ] {
            assert!(Timestamp::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn timestamp_a_partir_de_unix() {
        assert_eq!(Timestamp::from_unix(0).as_str(), "1970-01-01T00:00:00Z");
        assert_eq!(Timestamp::from_unix(1_781_000_000).as_str(), "2026-06-09T10:13:20Z");
        assert!(Timestamp::parse(Timestamp::now().as_str()).is_ok());
    }
}
