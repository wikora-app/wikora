//! # wikora-core
//!
//! Núcleo do Wikora: o formato de nota (frontmatter YAML + Markdown), os **links tipados**
//! (`[[depends-on::Outra nota]]`) e o grafo de um cofre, com checagem de saúde (lint).
//!
//! Princípio: os arquivos `.md` são a fonte da verdade. Tudo aqui pode ser reconstruído a
//! partir deles.
//!
//! ```
//! use wikora_core::{Author, Note, NoteType};
//!
//! let nota = Note::new("Escolha da stack", NoteType::Decision, Author::human("ana"), "Veja [[depends-on::Núcleo em Rust]].");
//! let texto = nota.render().unwrap();
//! let de_volta = Note::parse(&texto).unwrap();
//! assert_eq!(nota, de_volta);
//! assert_eq!(de_volta.links().len(), 1);
//! ```

pub mod audit;
pub mod diff;
pub mod error;
pub mod frontmatter;
pub mod id;
pub mod init;
pub mod link;
pub mod note;
pub mod proposal;
pub mod slug;
pub mod vault;

pub use audit::{AuditEntry, AuditLog};
pub use diff::{DiffLine, diff_lines, unified};
pub use error::{Error, Result};
pub use id::NoteId;
pub use init::{CONFIG_FILE, DATA_DIR, InitReport, init_vault, is_vault, local_author};
pub use link::{Link, LinkSource, LinkTarget, RelType, extract_links};
pub use note::{AiInfo, Author, AuthorKind, DeclaredLink, Meta, Note, NoteType, Review, Status, Timestamp};
pub use proposal::{
    Change, Decision, Proposal, ProposalStatus, ProposalStore, content_hash, set_review, validate_note_path,
};
pub use slug::slugify;
pub use vault::{
    Diagnostic, Edge, Graph, NoteFile, Severity, Unresolved, UnresolvedKind, Vault, VaultNote,
    list_note_files,
};
