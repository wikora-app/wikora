//! Agentes conectados e suas chaves de API (`.wikora/agents.json`).
//!
//! Cada agente tem um ID público (`agt_<ULID>`) e uma chave secreta (`wk_live_…`, 256 bits).
//! A chave aparece **uma única vez**, ao ser criada; o cofre guarda só o hash SHA-256.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use wikora_core::{NoteId, Timestamp};

use crate::{Error, Result};

/// Nome do arquivo do registro dentro de `.wikora/`.
pub const AGENTS_FILE: &str = "agents.json";
/// Prefixo das chaves (permite que detectores de segredos reconheçam vazamentos).
pub const KEY_PREFIX: &str = "wk_live_";
/// Prefixo dos IDs de agente.
pub const AGENT_PREFIX: &str = "agt_";

/// O que um agente pode fazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Buscar e ler notas e links.
    Read,
    /// Propor criar ou editar notas (sempre passa pela revisão humana).
    Propose,
}

impl Scope {
    pub fn parse(s: &str) -> Result<Scope> {
        match s.trim().to_ascii_lowercase().as_str() {
            "read" => Ok(Scope::Read),
            "propose" => Ok(Scope::Propose),
            other => Err(Error::Invalid(format!("permissão desconhecida “{other}” (use read ou propose)"))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Read => "read",
            Scope::Propose => "propose",
        }
    }
}

/// Um agente registrado no cofre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRecord {
    pub id: String,
    pub name: String,
    pub created: String,
    /// `sha256:<hex>` da chave.
    pub key_hash: String,
    /// Começo da chave, só para reconhecê-la (`wk_live_ab12…`).
    pub key_hint: String,
    pub scopes: Vec<Scope>,
    /// Pastas que o agente pode ver e onde pode propor (vazio = cofre inteiro).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default)]
    pub revoked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<String>,
}

impl AgentRecord {
    /// Autor usado nas propostas e na auditoria: `agent:<nome>`.
    pub fn actor(&self) -> String {
        format!("agent:{}", self.name)
    }

    pub fn can(&self, scope: Scope) -> bool {
        self.scopes.contains(&scope)
    }

    /// `true` se o caminho (relativo ao cofre, com `/`) está dentro das pastas liberadas.
    pub fn allows_path(&self, path: &str) -> bool {
        self.paths.is_empty()
            || self.paths.iter().any(|p| {
                let p = p.trim_matches('/');
                p.is_empty() || path == p || path.starts_with(&format!("{p}/"))
            })
    }
}

/// Por que uma autenticação falhou (detalhe só para a auditoria; o cliente recebe uma
/// mensagem genérica).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailure {
    Missing,
    UnknownAgent,
    Revoked,
    BadKey,
}

impl AuthFailure {
    pub fn detail(self) -> &'static str {
        match self {
            AuthFailure::Missing => "credenciais ausentes",
            AuthFailure::UnknownAgent => "agente desconhecido",
            AuthFailure::Revoked => "agente revogado",
            AuthFailure::BadKey => "chave incorreta",
        }
    }
}

/// Registro de agentes de um cofre.
#[derive(Debug, Clone)]
pub struct AgentRegistry {
    path: PathBuf,
}

impl AgentRegistry {
    pub fn for_vault(vault_root: impl AsRef<Path>) -> Self {
        AgentRegistry { path: vault_root.as_ref().join(".wikora").join(AGENTS_FILE) }
    }

    pub fn list(&self) -> Result<Vec<AgentRecord>> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(serde_json::from_str::<AgentsFile>(&text)?.agents),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(Error::io(&self.path, e)),
        }
    }

    /// Cria um agente e devolve o registro e a chave (que não é guardada em lugar nenhum).
    pub fn add(&self, name: &str, scopes: &[Scope], paths: &[String]) -> Result<(AgentRecord, String)> {
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty()
            || name.len() > 32
            || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(Error::Invalid(
                "o nome do agente deve ter de 1 a 32 letras, números, `-` ou `_`".into(),
            ));
        }
        if scopes.is_empty() {
            return Err(Error::Invalid("dê ao menos uma permissão (read ou propose)".into()));
        }
        let mut agents = self.list()?;
        if agents.iter().any(|a| !a.revoked && a.name == name) {
            return Err(Error::Invalid(format!("já existe um agente ativo chamado “{name}”")));
        }
        let key = generate_key()?;
        let mut unique_scopes: Vec<Scope> = Vec::new();
        for s in scopes {
            if !unique_scopes.contains(s) {
                unique_scopes.push(*s);
            }
        }
        let record = AgentRecord {
            id: format!("{AGENT_PREFIX}{}", NoteId::new()),
            name,
            created: Timestamp::now().to_string(),
            key_hash: hash_key(&key),
            key_hint: format!("{}…", &key[..KEY_PREFIX.len() + 4]),
            scopes: unique_scopes,
            paths: paths
                .iter()
                .map(|p| p.trim().trim_matches('/').to_string())
                .filter(|p| !p.is_empty())
                .collect(),
            revoked: false,
            last_used: None,
        };
        agents.push(record.clone());
        self.save(&agents)?;
        Ok((record, key))
    }

    /// Revoga um agente pelo ID ou pelo nome. A chave para de funcionar na hora.
    pub fn revoke(&self, ident: &str) -> Result<AgentRecord> {
        let ident = ident.trim();
        let mut agents = self.list()?;
        let found = agents
            .iter_mut()
            .find(|a| !a.revoked && (a.id == ident || a.name == ident.to_ascii_lowercase()))
            .ok_or_else(|| Error::NotFound(format!("nenhum agente ativo com o ID ou nome “{ident}”")))?;
        found.revoked = true;
        let out = found.clone();
        self.save(&agents)?;
        Ok(out)
    }

    /// Confere o ID e a chave de um agente.
    pub fn authenticate(&self, agent_id: &str, key: &str) -> std::result::Result<AgentRecord, AuthFailure> {
        if agent_id.trim().is_empty() || key.trim().is_empty() {
            return Err(AuthFailure::Missing);
        }
        let mut agents = self.list().map_err(|_| AuthFailure::UnknownAgent)?;
        let agent = agents.iter_mut().find(|a| a.id == agent_id.trim()).ok_or(AuthFailure::UnknownAgent)?;
        if !constant_time_eq(hash_key(key.trim()).as_bytes(), agent.key_hash.as_bytes()) {
            return Err(AuthFailure::BadKey);
        }
        if agent.revoked {
            return Err(AuthFailure::Revoked);
        }
        // Registra o último uso, no máximo uma vez por minuto.
        let now = Timestamp::now().to_string();
        let a_minute_ago = Timestamp::from_unix(unix_now().saturating_sub(60)).to_string();
        if agent.last_used.as_deref().is_none_or(|t| t < a_minute_ago.as_str()) {
            agent.last_used = Some(now);
            let out = agent.clone();
            let _ = self.save(&agents);
            return Ok(out);
        }
        Ok(agent.clone())
    }

    fn save(&self, agents: &[AgentRecord]) -> Result<()> {
        let dir = self.path.parent().expect("o registro fica dentro de .wikora");
        fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        let text = serde_json::to_string_pretty(&AgentsFile { agents: agents.to_vec() })? + "\n";
        let tmp = self.path.with_extension(format!("json.{}.tmp", NoteId::new()));
        fs::write(&tmp, text).map_err(|e| Error::io(&tmp, e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp, &self.path).map_err(|e| Error::io(&self.path, e))
    }
}

#[derive(Serialize, Deserialize)]
struct AgentsFile {
    agents: Vec<AgentRecord>,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Gera uma chave nova: `wk_live_` + 32 bytes aleatórios do sistema em base64url.
pub fn generate_key() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|e| Error::Internal(format!("sem fonte de números aleatórios: {e}")))?;
    Ok(format!("{KEY_PREFIX}{}", base64url(&bytes)))
}

/// `sha256:<hex>` da chave.
pub fn hash_key(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256:{hex}")
}

/// Comparação que leva o mesmo tempo com qualquer conteúdo (evita adivinhar a chave por tempo).
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chave_tem_formato_e_entropia_esperados() {
        let k = generate_key().unwrap();
        assert!(k.starts_with(KEY_PREFIX));
        assert_eq!(k.len(), KEY_PREFIX.len() + 43, "32 bytes em base64url sem preenchimento");
        assert_ne!(k, generate_key().unwrap());
        assert_eq!(base64url(b"\xfb\xff"), "-_8");
        assert_eq!(base64url(b"Man"), "TWFu");
    }

    #[test]
    fn cria_autentica_e_revoga() {
        let tmp = tempfile::tempdir().unwrap();
        let reg = AgentRegistry::for_vault(tmp.path());
        let (agent, key) = reg.add("Claude", &[Scope::Read, Scope::Propose, Scope::Read], &[]).unwrap();
        assert!(agent.id.starts_with(AGENT_PREFIX));
        assert_eq!(agent.name, "claude");
        assert_eq!(agent.scopes, vec![Scope::Read, Scope::Propose]);
        let raw = fs::read_to_string(tmp.path().join(".wikora/agents.json")).unwrap();
        assert!(!raw.contains(&key), "a chave nunca é gravada");
        assert!(raw.contains(&hash_key(&key)));

        let ok = reg.authenticate(&agent.id, &key).unwrap();
        assert!(ok.last_used.is_some());
        assert_eq!(reg.authenticate(&agent.id, "wk_live_errada"), Err(AuthFailure::BadKey));
        assert_eq!(reg.authenticate("agt_nada", &key), Err(AuthFailure::UnknownAgent));
        assert_eq!(reg.authenticate("", ""), Err(AuthFailure::Missing));

        reg.revoke("claude").unwrap();
        assert_eq!(reg.authenticate(&agent.id, &key), Err(AuthFailure::Revoked));
        assert!(reg.revoke("claude").is_err(), "já revogado");
        reg.add("claude", &[Scope::Read], &[]).unwrap();
    }

    #[test]
    fn validacoes_de_agente() {
        let tmp = tempfile::tempdir().unwrap();
        let reg = AgentRegistry::for_vault(tmp.path());
        assert!(reg.add("", &[Scope::Read], &[]).is_err());
        assert!(reg.add("com espaço", &[Scope::Read], &[]).is_err());
        assert!(reg.add("sem-permissao", &[], &[]).is_err());
        reg.add("bot", &[Scope::Read], &[]).unwrap();
        assert!(reg.add("BOT", &[Scope::Read], &[]).is_err(), "nome repetido");
        assert!(Scope::parse("escrever").is_err());
    }

    #[test]
    fn pastas_liberadas() {
        let tmp = tempfile::tempdir().unwrap();
        let reg = AgentRegistry::for_vault(tmp.path());
        let (all, _) = reg.add("todos", &[Scope::Read], &[]).unwrap();
        let (some, _) = reg.add("projetos", &[Scope::Read], &["/notes/projetos/".into()]).unwrap();
        assert!(all.allows_path("notes/x.md"));
        assert!(some.allows_path("notes/projetos/x.md"));
        assert!(!some.allows_path("notes/projetos-velhos/x.md"));
        assert!(!some.allows_path("notes/x.md"));
    }

    #[cfg(unix)]
    #[test]
    fn registro_so_pode_ser_lido_pelo_dono() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        AgentRegistry::for_vault(tmp.path()).add("bot", &[Scope::Read], &[]).unwrap();
        let mode = fs::metadata(tmp.path().join(".wikora/agents.json")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
