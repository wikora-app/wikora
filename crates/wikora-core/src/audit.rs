//! Log de auditoria: `.wikora/audit.jsonl`, uma linha JSON por ação, só acrescentando.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::note::Timestamp;

/// Nome do arquivo do log dentro de `.wikora/`.
pub const AUDIT_FILE: &str = "audit.jsonl";

/// Uma ação registrada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Quando (RFC 3339, UTC).
    pub ts: String,
    /// Quem: `human:<nome>` ou `agent:<nome>`.
    pub actor: String,
    /// O quê: `create`, `propose`, `accept`, `reject`…
    pub action: String,
    /// Sobre o quê: normalmente o caminho da nota.
    pub target: String,
    /// Resultado: `ok`, `pending`, `applied`, `rejected`, `conflict`…
    pub result: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AuditEntry {
    pub fn new(actor: impl Into<String>, action: &str, target: impl Into<String>, result: &str) -> Self {
        AuditEntry {
            ts: Timestamp::now().to_string(),
            actor: actor.into(),
            action: action.to_string(),
            target: target.into(),
            result: result.to_string(),
            proposal_id: None,
            detail: None,
        }
    }

    pub fn proposal(mut self, id: &str) -> Self {
        self.proposal_id = Some(id.to_string());
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// Log de auditoria de um cofre.
#[derive(Debug, Clone)]
pub struct AuditLog {
    path: PathBuf,
}

impl AuditLog {
    /// Log em `<cofre>/.wikora/audit.jsonl`.
    pub fn for_vault(vault_root: impl AsRef<Path>) -> Self {
        AuditLog { path: vault_root.as_ref().join(".wikora").join(AUDIT_FILE) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Acrescenta uma linha (nunca reescreve as anteriores).
    pub fn append(&self, entry: &AuditEntry) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let mut line = serde_json::to_string(entry)?;
        line.push('\n');
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| Error::io(&self.path, e))?;
        f.write_all(line.as_bytes()).map_err(|e| Error::io(&self.path, e))
    }

    /// As `n` entradas mais recentes, da mais nova para a mais antiga. Linhas ilegíveis são
    /// ignoradas.
    pub fn recent(&self, n: usize) -> Result<Vec<AuditEntry>> {
        let text = match fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(Error::io(&self.path, e)),
        };
        Ok(text.lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(n).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acrescenta_e_le_do_mais_novo_para_o_mais_antigo() {
        let tmp = tempfile::tempdir().unwrap();
        let log = AuditLog::for_vault(tmp.path());
        assert!(log.recent(5).unwrap().is_empty());
        log.append(&AuditEntry::new("agent:bot", "propose", "notes/a.md", "pending").proposal("P1")).unwrap();
        log.append(&AuditEntry::new("human:ana", "accept", "notes/a.md", "applied").proposal("P1")).unwrap();
        let r = log.recent(5).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].action, "accept");
        assert_eq!(r[1].proposal_id.as_deref(), Some("P1"));
        let raw = fs::read_to_string(log.path()).unwrap();
        assert_eq!(raw.lines().count(), 2);
        assert!(!raw.contains("detail"), "campos vazios não são gravados");
    }

    #[test]
    fn ignora_linhas_corrompidas() {
        let tmp = tempfile::tempdir().unwrap();
        let log = AuditLog::for_vault(tmp.path());
        log.append(&AuditEntry::new("human:ana", "create", "notes/a.md", "ok")).unwrap();
        let mut f = OpenOptions::new().append(true).open(log.path()).unwrap();
        f.write_all(b"isto nao e json\n").unwrap();
        assert_eq!(log.recent(10).unwrap().len(), 1);
    }
}
