//! Identificador imutável de nota (ULID).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::Error;

/// ID de nota: um ULID de 26 caracteres (Crockford Base32), sempre em maiúsculas.
///
/// O ID nunca muda, então renomear o arquivo ou o título não quebra links.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NoteId(String);

impl NoteId {
    /// Gera um ID novo (ordenável por data de criação).
    pub fn new() -> Self {
        NoteId(ulid::Ulid::generate().to_string())
    }

    /// Valida e normaliza (maiúsculas) um ID existente.
    pub fn parse(s: &str) -> Result<Self, Error> {
        ulid::Ulid::from_string(s.trim())
            .map(|u| NoteId(u.to_string()))
            .map_err(|_| Error::InvalidId(s.to_string()))
    }

    /// `true` se o texto é um ULID válido.
    pub fn looks_like(s: &str) -> bool {
        s.len() == 26 && ulid::Ulid::from_string(s).is_ok()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for NoteId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for NoteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for NoteId {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        Self::parse(s)
    }
}

impl Serialize for NoteId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for NoteId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        NoteId::parse(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aceita_ulid_valido_e_normaliza() {
        let id = NoteId::parse("01jh8k3q7m2x9v4t6b5n0zrwda").unwrap();
        assert_eq!(id.as_str(), "01JH8K3Q7M2X9V4T6B5N0ZRWDA");
    }

    #[test]
    fn rejeita_ids_invalidos() {
        assert!(NoteId::parse("").is_err());
        assert!(NoteId::parse("curto").is_err());
        assert!(NoteId::parse("01JH8K3Q7M2X9V4T6B5N0ZRWDI").is_err()); // 'I' não existe no alfabeto
        assert!(!NoteId::looks_like("Arquitetura do Wikora"));
    }

    #[test]
    fn ids_novos_sao_validos_e_unicos() {
        let a = NoteId::new();
        let b = NoteId::new();
        assert_ne!(a, b);
        assert!(NoteId::looks_like(a.as_str()));
    }
}
