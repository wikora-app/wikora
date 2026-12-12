//! Erros do núcleo.

use std::path::PathBuf;

/// Erro ao ler, validar ou gravar notas e cofres.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("a nota não começa com um bloco de frontmatter (`---`)")]
    MissingFrontmatter,
    #[error("o frontmatter não foi fechado com uma linha `---`")]
    UnterminatedFrontmatter,
    #[error("frontmatter inválido: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("a nota precisa de um título")]
    EmptyTitle,
    #[error("ID inválido (esperado um ULID de 26 caracteres): {0:?}")]
    InvalidId(String),
    #[error("data inválida (esperado RFC 3339, ex.: 2026-12-11T14:00:00-03:00): {0:?}")]
    InvalidTimestamp(String),
    #[error("autor inválido (esperado `human:<nome>` ou `agent:<nome>`): {0:?}")]
    InvalidAuthor(String),
    #[error("tipo de nota desconhecido: {0:?} (use note, person, project, decision, source, task ou memory)")]
    UnknownNoteType(String),
    #[error("tipo de relação desconhecido: {0:?}")]
    UnknownRelation(String),
    #[error("erro de E/S em {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("JSON inválido: {0}")]
    Json(#[from] serde_json::Error),
    #[error("proposta inválida: {0}")]
    InvalidProposal(String),
    #[error("nenhuma proposta pendente com o ID “{0}”")]
    ProposalNotFound(String),
    #[error("o início de ID “{0}” combina com mais de uma proposta; use mais caracteres")]
    ProposalAmbiguous(String),
    #[error("conflito: {0}")]
    Conflict(String),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io { path: path.into(), source }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
