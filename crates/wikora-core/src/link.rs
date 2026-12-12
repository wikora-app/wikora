//! Links tipados: `[[Título]]`, `[[relação::Título]]`, `[[ID|texto]]`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::id::NoteId;

/// Tipo de relação entre duas notas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RelType {
    /// Relacionado (padrão do `[[link]]` simples).
    #[default]
    Related,
    DependsOn,
    Supports,
    Contradicts,
    DerivedFrom,
    PartOf,
    Supersedes,
    Answers,
}

impl RelType {
    pub const ALL: [RelType; 8] = [
        RelType::Related,
        RelType::DependsOn,
        RelType::Supports,
        RelType::Contradicts,
        RelType::DerivedFrom,
        RelType::PartOf,
        RelType::Supersedes,
        RelType::Answers,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RelType::Related => "related",
            RelType::DependsOn => "depends-on",
            RelType::Supports => "supports",
            RelType::Contradicts => "contradicts",
            RelType::DerivedFrom => "derived-from",
            RelType::PartOf => "part-of",
            RelType::Supersedes => "supersedes",
            RelType::Answers => "answers",
        }
    }

    /// Rótulo em português para a interface.
    pub fn label_pt(self) -> &'static str {
        match self {
            RelType::Related => "relacionado",
            RelType::DependsOn => "depende de",
            RelType::Supports => "reforça",
            RelType::Contradicts => "contradiz",
            RelType::DerivedFrom => "derivado de",
            RelType::PartOf => "parte de",
            RelType::Supersedes => "substitui",
            RelType::Answers => "responde a",
        }
    }
}

impl fmt::Display for RelType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for RelType {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        RelType::ALL
            .into_iter()
            .find(|r| r.as_str() == s.trim().to_ascii_lowercase())
            .ok_or_else(|| Error::UnknownRelation(s.to_string()))
    }
}

/// Alvo de um link: o título de outra nota ou o ID dela.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LinkTarget {
    Title(String),
    Id(NoteId),
}

impl LinkTarget {
    /// Interpreta um texto como ID (se for um ULID válido) ou como título.
    pub fn from_text(s: &str) -> Self {
        match NoteId::parse(s) {
            Ok(id) if NoteId::looks_like(s.trim()) => LinkTarget::Id(id),
            _ => LinkTarget::Title(s.trim().to_string()),
        }
    }
}

/// De onde o link veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkSource {
    /// Escrito no corpo da nota (`[[...]]`).
    Body { line: usize },
    /// Declarado em `links:` no frontmatter.
    Frontmatter,
}

/// Um link encontrado em uma nota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub rel: RelType,
    pub target: LinkTarget,
    /// Texto exibido (`[[alvo|texto]]`).
    pub label: Option<String>,
    /// Prefixo `xxx::` que parece uma relação mas não é conhecida (o link vira `related`).
    pub unknown_rel: Option<String>,
    pub source: LinkSource,
}

/// Extrai os links do corpo de uma nota, ignorando blocos e trechos de código.
pub fn extract_links(body: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    for (idx, line) in body.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some((ch, n)) = fence_marker(trimmed) {
            match fence {
                None => fence = Some((ch, n)),
                Some((c0, n0)) if c0 == ch && n >= n0 && trimmed[n..].trim().is_empty() => fence = None,
                _ => {}
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        scan_line(line, idx + 1, &mut out);
    }
    out
}

fn fence_marker(line: &str) -> Option<(u8, usize)> {
    let b = line.as_bytes();
    let first = *b.first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let n = b.iter().take_while(|&&c| c == first).count();
    (n >= 3).then_some((first, n))
}

fn scan_line(line: &str, lineno: usize, out: &mut Vec<Link>) {
    let b = line.as_bytes();
    let mut i = 0;
    let mut code: Option<usize> = None;
    while i < b.len() {
        match b[i] {
            b'`' => {
                let start = i;
                while i < b.len() && b[i] == b'`' {
                    i += 1;
                }
                let run = i - start;
                match code {
                    None => code = Some(run),
                    Some(n) if n == run => code = None,
                    _ => {}
                }
            }
            b'[' if code.is_none() && b.get(i + 1) == Some(&b'[') => {
                if let Some(end) = line[i + 2..].find("]]") {
                    let inner = &line[i + 2..i + 2 + end];
                    if !inner.contains('[') {
                        if let Some(link) = parse_inner(inner, lineno) {
                            out.push(link);
                        }
                    }
                    i += 2 + end + 2;
                } else {
                    i += 2;
                }
            }
            _ => i += 1,
        }
    }
}

fn parse_inner(inner: &str, lineno: usize) -> Option<Link> {
    let (target_part, label) = match inner.split_once('|') {
        Some((t, l)) => (t.trim(), Some(l.trim().to_string()).filter(|s| !s.is_empty())),
        None => (inner.trim(), None),
    };
    if target_part.is_empty() {
        return None;
    }
    let mut unknown_rel = None;
    let (rel, rest) = match target_part.split_once("::") {
        Some((r, t)) if !t.trim().is_empty() => match r.trim().parse::<RelType>() {
            Ok(rel) => (rel, t.trim()),
            Err(_) => {
                if looks_like_rel(r.trim()) {
                    unknown_rel = Some(r.trim().to_string());
                }
                (RelType::Related, target_part)
            }
        },
        _ => (RelType::Related, target_part),
    };
    Some(Link {
        rel,
        target: LinkTarget::from_text(rest),
        label,
        unknown_rel,
        source: LinkSource::Body { line: lineno },
    })
}

fn looks_like_rel(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(s: &str) -> LinkTarget {
        LinkTarget::Title(s.to_string())
    }

    #[test]
    fn link_simples_e_tipado() {
        let l = extract_links("Veja [[Outra nota]] e [[depends-on::Núcleo em Rust]].");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].rel, RelType::Related);
        assert_eq!(l[0].target, title("Outra nota"));
        assert_eq!(l[1].rel, RelType::DependsOn);
        assert_eq!(l[1].target, title("Núcleo em Rust"));
    }

    #[test]
    fn link_por_id_com_texto() {
        let l = extract_links("[[supports::01JH8K3Q7M2X9V4T6B5N0ZRWDA|a decisão]]");
        assert_eq!(l.len(), 1);
        assert!(matches!(l[0].target, LinkTarget::Id(_)));
        assert_eq!(l[0].label.as_deref(), Some("a decisão"));
        assert_eq!(l[0].rel, RelType::Supports);
    }

    #[test]
    fn relacao_desconhecida_vira_related_e_e_sinalizada() {
        let l = extract_links("[[foo::Algo]]");
        assert_eq!(l[0].rel, RelType::Related);
        assert_eq!(l[0].target, title("foo::Algo"));
        assert_eq!(l[0].unknown_rel.as_deref(), Some("foo"));
    }

    #[test]
    fn ignora_codigo_em_bloco_e_em_linha() {
        let body = "texto `[[no código]]` fim\n```\n[[em bloco]]\n```\n~~~rust\n[[tilde]]\n~~~\n[[fora]]";
        let l = extract_links(body);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].target, title("fora"));
        assert_eq!(l[0].source, LinkSource::Body { line: 8 });
    }

    #[test]
    fn ignora_links_vazios_e_malformados() {
        assert!(extract_links("[[]] [[   ]] [[aberto").is_empty());
        assert!(extract_links("[[a [[b]]").iter().all(|l| l.target == title("b")));
    }

    #[test]
    fn varios_links_na_mesma_linha() {
        let l = extract_links("[[A]] [[contradicts::B]] [[C|rótulo]]");
        assert_eq!(l.len(), 3);
        assert_eq!(l[1].rel, RelType::Contradicts);
        assert_eq!(l[2].label.as_deref(), Some("rótulo"));
    }

    #[test]
    fn rel_type_ida_e_volta() {
        for r in RelType::ALL {
            assert_eq!(r.as_str().parse::<RelType>().unwrap(), r);
        }
        assert!("nada".parse::<RelType>().is_err());
    }
}
