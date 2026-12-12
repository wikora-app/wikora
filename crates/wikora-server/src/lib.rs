//! # wikora-server
//!
//! Como agentes de IA se conectam a um cofre do Wikora:
//!
//! - [`agents`]: agentes registrados e suas chaves de API (só o hash fica guardado);
//! - [`service`]: as operações que um agente pode fazer, com permissões e auditoria;
//! - [`mcp`]: o protocolo MCP (JSON-RPC), pela entrada e saída padrão (`wikora mcp`);
//! - [`http`]: a API HTTP local (`wikora serve`), incluindo MCP em `POST /v1/mcp`.
//!
//! Agentes nunca gravam direto: as ferramentas de escrita criam propostas que um humano revisa.

pub mod agents;
pub mod http;
pub mod mcp;
pub mod service;

use std::path::PathBuf;

pub use agents::{AgentRecord, AgentRegistry, AuthFailure, Scope};
pub use http::HttpServer;
pub use mcp::{McpSession, serve_stdio};
pub use service::Service;

/// Versão do servidor (informada no MCP e na API).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Erro do servidor.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// O agente não tem permissão para isso.
    #[error("sem permissão: {0}")]
    Forbidden(String),
    #[error("não encontrado: {0}")]
    NotFound(String),
    #[error("pedido inválido: {0}")]
    Invalid(String),
    #[error("erro interno: {0}")]
    Internal(String),
    #[error("erro de E/S em {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("JSON inválido: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Core(#[from] wikora_core::Error),
    #[error(transparent)]
    Index(#[from] wikora_index::IndexError),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io { path: path.into(), source }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
