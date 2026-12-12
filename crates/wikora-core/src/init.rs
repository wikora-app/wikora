//! Criação de cofres e autor local.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::note::{Author, Note, NoteType};
use crate::vault::list_note_files;

/// Pasta de dados do cofre.
pub const DATA_DIR: &str = ".wikora";
/// Arquivo de configuração dentro de [`DATA_DIR`]; a presença dele marca um cofre criado.
pub const CONFIG_FILE: &str = "config.toml";

/// O que [`init_vault`] fez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitReport {
    /// A pasta já era um cofre; nada foi alterado.
    pub already: bool,
    /// Notas de boas-vindas criadas (caminhos absolutos).
    pub created_notes: Vec<PathBuf>,
}

/// `true` se a pasta tem `.wikora/` (é a raiz de um cofre).
pub fn is_vault(dir: impl AsRef<Path>) -> bool {
    dir.as_ref().join(DATA_DIR).is_dir()
}

/// Cria um cofre: `notes/`, `raw/`, `.wikora/config.toml` e `.wikora/.gitignore`. Se a pasta
/// ainda não tiver notas, cria duas notas de boas-vindas assinadas por `author`.
pub fn init_vault(dir: impl AsRef<Path>, author: &Author) -> Result<InitReport> {
    let dir = dir.as_ref();
    let data = dir.join(DATA_DIR);
    if data.join(CONFIG_FILE).exists() {
        return Ok(InitReport { already: true, created_notes: Vec::new() });
    }
    for sub in ["notes", "raw", DATA_DIR] {
        let p = dir.join(sub);
        fs::create_dir_all(&p).map_err(|e| Error::io(&p, e))?;
    }
    write(&data.join(CONFIG_FILE), "# Configuração do cofre Wikora\nversion = 1\n")?;
    write(&data.join(".gitignore"), "# O índice é reconstruído a partir das notas\nindex.db\nindex.db-*\n")?;

    let mut created_notes = Vec::new();
    if list_note_files(dir)?.is_empty() {
        let welcome = Note::new(
            "Bem-vindo ao Wikora",
            NoteType::Note,
            author.clone(),
            "# Bem-vindo ao Wikora\n\nEste é o seu cofre. Cada nota é um arquivo `.md` na pasta `notes/`, e você pode editá-las em qualquer editor.\n\n- Para ligar ideias com significado, veja [[depends-on::Links tipados]].\n- Material bruto (PDFs, artigos, transcrições) vai em `raw/`.\n- Comandos úteis: `wikora new`, `wikora search`, `wikora links` e `wikora lint`.\n",
        );
        let typed = Note::new(
            "Links tipados",
            NoteType::Note,
            author.clone(),
            "# Links tipados\n\nAlém do link simples entre colchetes duplos, você pode dizer **como** as notas se relacionam, escrevendo a relação antes do título, por exemplo `depends-on::Outra nota`.\n\nRelações: `related`, `depends-on`, `supports`, `contradicts`, `derived-from`, `part-of`, `supersedes` e `answers`.\n\nEsta nota faz [[part-of::Bem-vindo ao Wikora]].\n",
        );
        for (note, file) in [(welcome, "bem-vindo-ao-wikora.md"), (typed, "links-tipados.md")] {
            let path = dir.join("notes").join(file);
            write(&path, &note.render()?)?;
            created_notes.push(path);
        }
    }
    Ok(InitReport { already: false, created_notes })
}

/// Autor das ações feitas por quem está usando o computador: a variável `WIKORA_AUTHOR`, se
/// for válida, ou `human:<usuário do sistema>`.
pub fn local_author() -> Author {
    if let Some(a) = env::var("WIKORA_AUTHOR").ok().and_then(|v| v.parse::<Author>().ok()) {
        return a;
    }
    let user = env::var("USER").or_else(|_| env::var("USERNAME")).unwrap_or_default();
    let user: String = user.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.')).collect();
    Author::human(if user.is_empty() { "anon".to_string() } else { user })
}

fn write(path: &Path, content: &str) -> Result<()> {
    fs::write(path, content).map_err(|e| Error::io(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Vault;

    #[test]
    fn cria_cofre_com_boas_vindas_e_nao_repete() {
        let tmp = tempfile::tempdir().unwrap();
        let author = Author::human("ana");
        assert!(!is_vault(tmp.path()));
        let r = init_vault(tmp.path(), &author).unwrap();
        assert!(!r.already);
        assert_eq!(r.created_notes.len(), 2);
        assert!(is_vault(tmp.path()));
        let v = Vault::open(tmp.path()).unwrap();
        assert_eq!(v.notes.len(), 2);
        assert!(v.lint().is_empty(), "as boas-vindas não têm problemas");
        assert!(init_vault(tmp.path(), &author).unwrap().already);
    }

    #[test]
    fn pasta_com_notas_nao_ganha_boas_vindas() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("existente.md"), "# texto\n").unwrap();
        let r = init_vault(tmp.path(), &Author::human("ana")).unwrap();
        assert!(r.created_notes.is_empty());
    }
}
