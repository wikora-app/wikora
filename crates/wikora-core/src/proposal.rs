//! Propostas de edição.
//!
//! Agentes não gravam direto no cofre: eles **propõem** uma mudança (criar ou editar uma nota),
//! que fica em `.wikora/proposals/<id>.json` até um humano aceitar ou rejeitar. Cada passo vai
//! para o log de auditoria. Propostas decididas são arquivadas em `.wikora/proposals/archive/`.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::audit::{AuditEntry, AuditLog};
use crate::diff;
use crate::error::{Error, Result};
use crate::frontmatter;
use crate::id::NoteId;
use crate::note::{AiInfo, Author, Note, Review, Timestamp};
use crate::vault::Vault;

/// Pasta das propostas dentro de `.wikora/`.
pub const PROPOSALS_DIR: &str = "proposals";
const ARCHIVE_DIR: &str = "archive";
const BLOCKED_TOP_DIRS: [&str; 3] = ["raw", "target", "node_modules"];

/// Situação de uma proposta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProposalStatus {
    Pending,
    Accepted,
    Rejected,
}

impl ProposalStatus {
    pub fn label_pt(self) -> &'static str {
        match self {
            ProposalStatus::Pending => "pendente",
            ProposalStatus::Accepted => "aceita",
            ProposalStatus::Rejected => "rejeitada",
        }
    }
}

/// A mudança proposta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Change {
    /// Criar uma nota nova em `path`.
    Create { path: String, content: String },
    /// Substituir o conteúdo da nota `note_id`. `base_hash` identifica a versão sobre a qual a
    /// proposta foi feita, para detectar se a nota mudou antes da decisão.
    Update { note_id: NoteId, path: String, base_hash: String, content: String },
}

impl Change {
    pub fn path(&self) -> &str {
        match self {
            Change::Create { path, .. } | Change::Update { path, .. } => path,
        }
    }

    pub fn content(&self) -> &str {
        match self {
            Change::Create { content, .. } | Change::Update { content, .. } => content,
        }
    }

    pub fn label_pt(&self) -> &'static str {
        match self {
            Change::Create { .. } => "criar",
            Change::Update { .. } => "editar",
        }
    }
}

/// Quem decidiu, quando e por quê.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub by: String,
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Uma proposta de edição.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    pub status: ProposalStatus,
    pub created: String,
    /// Quem propôs: `agent:<nome>` ou `human:<nome>`.
    pub actor: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    pub change: Change,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decision>,
}

impl Proposal {
    /// Título da nota proposta, se o conteúdo for legível.
    pub fn title(&self) -> Option<String> {
        Note::parse(self.change.content()).ok().map(|n| n.meta.title)
    }
}

/// Propostas de um cofre.
#[derive(Debug, Clone)]
pub struct ProposalStore {
    root: PathBuf,
    dir: PathBuf,
    archive: PathBuf,
    audit: AuditLog,
}

impl ProposalStore {
    pub fn for_vault(vault_root: impl AsRef<Path>) -> Self {
        let root = vault_root.as_ref().to_path_buf();
        let dir = root.join(".wikora").join(PROPOSALS_DIR);
        ProposalStore { archive: dir.join(ARCHIVE_DIR), dir, audit: AuditLog::for_vault(&root), root }
    }

    /// Propõe criar uma nota nova em `path` (relativo ao cofre) com o conteúdo `content`.
    pub fn propose_create(
        &self,
        actor: &Author,
        summary: &str,
        path: &str,
        content: &str,
    ) -> Result<Proposal> {
        let rel = validate_note_path(path)?;
        let note = parse_proposed(content)?;
        if self.root.join(&rel).exists() {
            return Err(Error::InvalidProposal(format!("já existe um arquivo em {rel}")));
        }
        let vault = Vault::open(&self.root)?;
        if vault.get(&note.meta.id).is_some() {
            return Err(Error::InvalidProposal(format!("o ID {} já é usado por outra nota", note.meta.id)));
        }
        let title_key = note.meta.title.to_lowercase();
        if vault.notes.iter().any(|n| n.note.meta.title.to_lowercase() == title_key) {
            return Err(Error::InvalidProposal(format!(
                "já existe uma nota com o título “{}”",
                note.meta.title
            )));
        }
        for p in self.pending()? {
            if matches!(&p.change, Change::Create { path, .. } if *path == rel) {
                return Err(Error::InvalidProposal(format!("a proposta {} já cria {rel}", p.id)));
            }
        }
        let content = prepare_content(content, actor)?;
        self.store_new(actor, summary, Change::Create { path: rel, content })
    }

    /// Propõe substituir o conteúdo da nota `note_id`.
    pub fn propose_update(
        &self,
        actor: &Author,
        summary: &str,
        note_id: &NoteId,
        content: &str,
    ) -> Result<Proposal> {
        let note = parse_proposed(content)?;
        if &note.meta.id != note_id {
            return Err(Error::InvalidProposal(format!("o conteúdo precisa manter o ID {note_id}")));
        }
        let vault = Vault::open(&self.root)?;
        let vn = vault
            .get(note_id)
            .ok_or_else(|| Error::InvalidProposal(format!("nenhuma nota com o ID {note_id}")))?;
        let abs = self.root.join(&vn.path);
        let current = fs::read_to_string(&abs).map_err(|e| Error::io(&abs, e))?;
        let content = prepare_content(content, actor)?;
        if content == current {
            return Err(Error::InvalidProposal("a proposta não muda nada na nota".into()));
        }
        let change = Change::Update {
            note_id: note_id.clone(),
            path: path_key(&vn.path),
            base_hash: content_hash(&current),
            content,
        };
        self.store_new(actor, summary, change)
    }

    /// Caminho livre na pasta `dir` (relativa ao cofre) para uma nota nova: nem existe no disco
    /// nem já foi proposto.
    pub fn free_note_path(&self, dir: &str, slug: &str) -> Result<String> {
        let dir = dir.trim().trim_matches('/');
        let base = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let taken: Vec<String> = self.pending()?.iter().map(|p| p.change.path().to_string()).collect();
        let mut i = 1;
        loop {
            let rel = if i == 1 { format!("{base}{slug}.md") } else { format!("{base}{slug}-{i}.md") };
            if !self.root.join(&rel).exists() && !taken.contains(&rel) {
                return Ok(rel);
            }
            i += 1;
        }
    }

    /// Propostas pendentes, da mais antiga para a mais nova.
    pub fn pending(&self) -> Result<Vec<Proposal>> {
        read_all(&self.dir)
    }

    /// Propostas já decididas, da mais antiga para a mais nova.
    pub fn archived(&self) -> Result<Vec<Proposal>> {
        read_all(&self.archive)
    }

    /// Proposta pendente pelo ID completo ou pelo começo dele (mínimo 4 caracteres).
    pub fn get(&self, id: &str) -> Result<Proposal> {
        let key = id.trim().to_ascii_uppercase();
        let pending = self.pending()?;
        if let Some(p) = pending.iter().find(|p| p.id == key) {
            return Ok(p.clone());
        }
        if key.len() < 4 {
            return Err(Error::ProposalNotFound(id.to_string()));
        }
        let mut found: Vec<_> = pending.into_iter().filter(|p| p.id.starts_with(&key)).collect();
        match found.len() {
            0 => Err(Error::ProposalNotFound(id.to_string())),
            1 => Ok(found.remove(0)),
            _ => Err(Error::ProposalAmbiguous(id.to_string())),
        }
    }

    /// Diferença (formato unificado) entre a nota atual e a proposta.
    pub fn diff(&self, p: &Proposal, context: usize) -> Result<String> {
        let current = match &p.change {
            Change::Create { .. } => String::new(),
            Change::Update { note_id, path, .. } => {
                self.locate(note_id, path)?.map(|(_, text)| text).unwrap_or_default()
            }
        };
        Ok(diff::unified(&current, p.change.content(), context))
    }

    /// Aplica a proposta no cofre. Recusa (com [`Error::Conflict`]) se a nota mudou depois da
    /// proposta, a menos que `force` seja `true`.
    pub fn accept(&self, id: &str, by: &Author, force: bool) -> Result<Proposal> {
        let mut p = self.get(id)?;
        let target: PathBuf = match &p.change {
            Change::Create { path, .. } => {
                let target = self.root.join(validate_note_path(path)?);
                if target.exists() {
                    return Err(self.conflict(&p, by, format!("já existe um arquivo em {path}")));
                }
                target
            }
            Change::Update { note_id, path, base_hash, .. } => match self.locate(note_id, path)? {
                None => {
                    return Err(self.conflict(&p, by, format!("a nota {note_id} não existe mais no cofre")));
                }
                Some((abs, current)) => {
                    if !force && &content_hash(&current) != base_hash {
                        return Err(self.conflict(
                            &p,
                            by,
                            "a nota mudou depois da proposta; veja o diff de novo ou aceite forçando".into(),
                        ));
                    }
                    abs
                }
            },
        };
        let mut content = p.change.content().to_string();
        if actor_is_agent(&p.actor) {
            content = set_review(&content, Review::Accepted)?;
        }
        write_atomic(&target, &content)?;
        let rel = path_key(target.strip_prefix(&self.root).unwrap_or(&target));
        p.status = ProposalStatus::Accepted;
        p.decision = Some(Decision { by: by.to_string(), at: Timestamp::now().to_string(), reason: None });
        self.archive(&p)?;
        self.audit.append(&AuditEntry::new(by.to_string(), "accept", rel, "applied").proposal(&p.id))?;
        Ok(p)
    }

    /// Rejeita a proposta sem mexer no cofre.
    pub fn reject(&self, id: &str, by: &Author, reason: Option<&str>) -> Result<Proposal> {
        let mut p = self.get(id)?;
        let reason = reason.map(str::trim).filter(|r| !r.is_empty()).map(str::to_string);
        p.status = ProposalStatus::Rejected;
        p.decision =
            Some(Decision { by: by.to_string(), at: Timestamp::now().to_string(), reason: reason.clone() });
        self.archive(&p)?;
        let mut entry =
            AuditEntry::new(by.to_string(), "reject", p.change.path(), "rejected").proposal(&p.id);
        if let Some(r) = reason {
            entry = entry.detail(r);
        }
        self.audit.append(&entry)?;
        Ok(p)
    }

    fn store_new(&self, actor: &Author, summary: &str, change: Change) -> Result<Proposal> {
        let p = Proposal {
            id: NoteId::new().to_string(),
            status: ProposalStatus::Pending,
            created: Timestamp::now().to_string(),
            actor: actor.to_string(),
            summary: summary.trim().to_string(),
            change,
            decision: None,
        };
        fs::create_dir_all(&self.dir).map_err(|e| Error::io(&self.dir, e))?;
        write_atomic(&self.dir.join(format!("{}.json", p.id)), &(serde_json::to_string_pretty(&p)? + "\n"))?;
        self.audit.append(
            &AuditEntry::new(p.actor.clone(), "propose", p.change.path(), "pending").proposal(&p.id),
        )?;
        Ok(p)
    }

    fn archive(&self, p: &Proposal) -> Result<()> {
        fs::create_dir_all(&self.archive).map_err(|e| Error::io(&self.archive, e))?;
        write_atomic(
            &self.archive.join(format!("{}.json", p.id)),
            &(serde_json::to_string_pretty(p)? + "\n"),
        )?;
        let pending = self.dir.join(format!("{}.json", p.id));
        fs::remove_file(&pending).map_err(|e| Error::io(&pending, e))
    }

    fn conflict(&self, p: &Proposal, by: &Author, msg: String) -> Error {
        let entry = AuditEntry::new(by.to_string(), "accept", p.change.path(), "conflict")
            .proposal(&p.id)
            .detail(&msg);
        match self.audit.append(&entry) {
            Ok(()) => Error::Conflict(msg),
            Err(e) => e,
        }
    }

    /// Acha a nota de uma proposta de edição: no caminho gravado ou, se ela foi movida, pelo ID.
    fn locate(&self, note_id: &NoteId, path: &str) -> Result<Option<(PathBuf, String)>> {
        let abs = self.root.join(path);
        if let Ok(text) = fs::read_to_string(&abs) {
            if Note::parse(&text).is_ok_and(|n| &n.meta.id == note_id) {
                return Ok(Some((abs, text)));
            }
        }
        let vault = Vault::open(&self.root)?;
        Ok(match vault.get(note_id) {
            Some(vn) => {
                let abs = self.root.join(&vn.path);
                let text = fs::read_to_string(&abs).map_err(|e| Error::io(&abs, e))?;
                Some((abs, text))
            }
            None => None,
        })
    }
}

/// Valida o caminho de uma nota nova: relativo, dentro do cofre, terminando em `.md` e fora de
/// pastas ocultas e de `raw/`. Devolve o caminho normalizado com `/`.
pub fn validate_note_path(path: &str) -> Result<String> {
    let bad = |why: &str| Error::InvalidProposal(format!("caminho “{path}” inválido: {why}"));
    let p = Path::new(path.trim());
    if path.trim().is_empty() || p.is_absolute() {
        return Err(bad("precisa ser relativo ao cofre"));
    }
    let mut parts = Vec::new();
    for c in p.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return Err(bad("não pode sair do cofre")),
        }
    }
    if parts.iter().any(|s| s.starts_with('.')) {
        return Err(bad("não pode ficar em pasta ou arquivo oculto"));
    }
    if parts.first().is_some_and(|s| BLOCKED_TOP_DIRS.contains(&s.as_str())) {
        return Err(bad("essa pasta não guarda notas"));
    }
    if !parts.last().is_some_and(|s| s.ends_with(".md")) {
        return Err(bad("precisa terminar em .md"));
    }
    Ok(parts.join("/"))
}

/// Impressão digital do conteúdo de um arquivo (FNV-1a 64 bits), para detectar mudanças.
pub fn content_hash(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("fnv1a64:{h:016x}")
}

/// Marca `ai.review` no frontmatter mexendo só nessa linha quando possível (para o diff mostrar
/// apenas o que mudou); se o formato não permitir, regrava o frontmatter inteiro.
pub fn set_review(content: &str, review: Review) -> Result<String> {
    let value = match review {
        Review::Pending => "pending",
        Review::Accepted => "accepted",
        Review::Rejected => "rejected",
    };
    if let Some(edited) = set_review_textual(content, value) {
        if Note::parse(&edited).is_ok_and(|n| n.meta.ai.is_some_and(|a| a.review == Some(review))) {
            return Ok(edited);
        }
    }
    let mut note = Note::parse(content)?;
    note.meta.ai.get_or_insert(AiInfo { generated: true, model: None, review: None }).review = Some(review);
    note.render()
}

fn set_review_textual(content: &str, value: &str) -> Option<String> {
    let (yaml, _) = frontmatter::split(content).ok()?;
    let start = yaml.as_ptr() as usize - content.as_ptr() as usize;
    let mut lines: Vec<String> = yaml.lines().map(str::to_string).collect();
    if let Some(i) = lines.iter().position(|l| l.starts_with(' ') && l.trim_start().starts_with("review:")) {
        let indent: String = lines[i].chars().take_while(|c| *c == ' ').collect();
        lines[i] = format!("{indent}review: {value}");
    } else if let Some(i) = lines.iter().position(|l| l.trim_end() == "ai:") {
        lines.insert(i + 1, format!("  review: {value}"));
    } else if lines.iter().any(|l| l.starts_with("ai:")) {
        return None;
    } else {
        lines.extend(["ai:".to_string(), "  generated: true".to_string(), format!("  review: {value}")]);
    }
    Some(format!("{}{}\n{}", &content[..start], lines.join("\n"), &content[start + yaml.len()..]))
}

fn parse_proposed(content: &str) -> Result<Note> {
    Note::parse(content).map_err(|e| Error::InvalidProposal(format!("o conteúdo não é uma nota válida: {e}")))
}

fn prepare_content(content: &str, actor: &Author) -> Result<String> {
    if actor.is_agent() { set_review(content, Review::Pending) } else { Ok(content.to_string()) }
}

fn actor_is_agent(actor: &str) -> bool {
    actor.parse::<Author>().is_ok_and(|a| a.is_agent())
}

fn read_all(dir: &Path) -> Result<Vec<Proposal>> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(dir, e)),
    };
    let mut out = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| Error::io(dir, e))?.path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
            out.push(serde_json::from_str::<Proposal>(&text)?);
        }
    }
    out.sort_by(|a, b| (&a.created, &a.id).cmp(&(&b.created, &b.id)));
    Ok(out)
}

/// Grava num arquivo temporário e renomeia, para nunca deixar um arquivo pela metade.
fn write_atomic(path: &Path, content: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{file_name}.{}.tmp", NoteId::new()));
    fs::write(&tmp, content).map_err(|e| Error::io(&tmp, e))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        Error::io(path, e)
    })
}

fn path_key(p: &Path) -> String {
    p.iter().map(|c| c.to_string_lossy()).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::NoteType;

    const ALFA: &str = "---\nid: 01JH8K3Q7M2X9V4T6B5N0ZRWDA\ntype: note\ntitle: Alfa\ncreated: 2026-12-11T10:00:00Z\nauthor: human:ana\ntags: [um, dois]\n---\n\nTexto original de Alfa.\n";

    fn vault() -> (tempfile::TempDir, ProposalStore) {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("notes")).unwrap();
        fs::write(tmp.path().join("notes/alfa.md"), ALFA).unwrap();
        let store = ProposalStore::for_vault(tmp.path());
        (tmp, store)
    }

    fn agent() -> Author {
        Author::agent("bot")
    }
    fn ana() -> Author {
        Author::human("ana")
    }
    fn alfa_id() -> NoteId {
        NoteId::parse("01JH8K3Q7M2X9V4T6B5N0ZRWDA").unwrap()
    }

    fn new_note_text(title: &str) -> String {
        Note::new(title, NoteType::Note, agent(), format!("# {title}\n\nLigada a [[Alfa]].\n"))
            .render()
            .unwrap()
    }

    #[test]
    fn proposta_de_nota_nova_so_grava_ao_aceitar() {
        let (tmp, store) = vault();
        let p = store
            .propose_create(&agent(), "resumo da fonte", "notes/beta.md", &new_note_text("Beta"))
            .unwrap();
        assert_eq!(p.status, ProposalStatus::Pending);
        assert!(!tmp.path().join("notes/beta.md").exists());
        assert_eq!(store.pending().unwrap().len(), 1);
        assert!(p.change.content().contains("review: pending"));

        let d = store.diff(&p, 3).unwrap();
        assert!(d.contains("+title: Beta") && d.starts_with("@@ -0,0 +1,"), "{d}");

        let done = store.accept(&p.id, &ana(), false).unwrap();
        assert_eq!(done.status, ProposalStatus::Accepted);
        let written = Note::parse(&fs::read_to_string(tmp.path().join("notes/beta.md")).unwrap()).unwrap();
        assert_eq!(written.meta.ai.unwrap().review, Some(Review::Accepted));
        assert!(store.pending().unwrap().is_empty());
        assert_eq!(store.archived().unwrap()[0].decision.as_ref().unwrap().by, "human:ana");

        let log = AuditLog::for_vault(tmp.path()).recent(10).unwrap();
        let actions: Vec<_> = log.iter().map(|e| (e.action.as_str(), e.result.as_str())).collect();
        assert_eq!(actions, vec![("accept", "applied"), ("propose", "pending")]);
    }

    #[test]
    fn edicao_aceita_e_conflito_quando_a_nota_muda() {
        let (tmp, store) = vault();
        let novo = ALFA.replace("Texto original de Alfa.", "Texto revisado pelo agente.");
        let p = store.propose_update(&agent(), "melhora o texto", &alfa_id(), &novo).unwrap();
        let d = store.diff(&p, 1).unwrap();
        assert!(d.contains("-Texto original de Alfa.") && d.contains("+Texto revisado pelo agente."), "{d}");
        assert!(d.contains("+ai:"), "a marcação de revisão aparece no diff: {d}");
        assert!(!d.contains("-tags") && !d.contains("+tags"), "o resto do frontmatter não muda: {d}");

        fs::write(tmp.path().join("notes/alfa.md"), ALFA.replace("original", "editado à mão")).unwrap();
        let err = store.accept(&p.id[..8], &ana(), false).unwrap_err();
        assert!(matches!(err, Error::Conflict(_)), "{err}");
        assert_eq!(store.pending().unwrap().len(), 1, "a proposta continua pendente");

        store.accept(&p.id, &ana(), true).unwrap();
        let text = fs::read_to_string(tmp.path().join("notes/alfa.md")).unwrap();
        assert!(text.contains("Texto revisado pelo agente.") && text.contains("review: accepted"), "{text}");
        let log = AuditLog::for_vault(tmp.path()).recent(10).unwrap();
        assert!(log.iter().any(|e| e.result == "conflict"));
    }

    #[test]
    fn rejeitar_nao_mexe_no_cofre() {
        let (tmp, store) = vault();
        let novo = ALFA.replace("original", "trocado");
        let p = store.propose_update(&agent(), "", &alfa_id(), &novo).unwrap();
        let r = store.reject(&p.id, &ana(), Some("  não concordo  ")).unwrap();
        assert_eq!(r.status, ProposalStatus::Rejected);
        assert_eq!(r.decision.unwrap().reason.as_deref(), Some("não concordo"));
        assert_eq!(fs::read_to_string(tmp.path().join("notes/alfa.md")).unwrap(), ALFA);
        assert!(store.pending().unwrap().is_empty());
        let log = AuditLog::for_vault(tmp.path()).recent(1).unwrap();
        assert_eq!((log[0].action.as_str(), log[0].detail.as_deref()), ("reject", Some("não concordo")));
    }

    #[test]
    fn validacoes_de_proposta() {
        let (_tmp, store) = vault();
        let beta = new_note_text("Beta");
        for bad in
            ["../fora.md", "/abs.md", "raw/x.md", ".wikora/x.md", "notes/.oculta.md", "notes/x.txt", ""]
        {
            assert!(
                matches!(store.propose_create(&agent(), "", bad, &beta), Err(Error::InvalidProposal(_))),
                "{bad}"
            );
        }
        assert!(store.propose_create(&agent(), "", "notes/x.md", "sem frontmatter").is_err());
        assert!(store.propose_create(&agent(), "", "notes/alfa.md", &beta).is_err(), "arquivo já existe");
        assert!(
            store.propose_create(&agent(), "", "notes/a2.md", &ALFA.replace("Alfa", "Outra")).is_err(),
            "ID repetido"
        );
        assert!(
            store.propose_create(&agent(), "", "notes/a3.md", &new_note_text("alfa")).is_err(),
            "título repetido"
        );

        store.propose_create(&agent(), "", "notes/beta.md", &beta).unwrap();
        assert!(
            store.propose_create(&agent(), "", "notes/beta.md", &new_note_text("Gama")).is_err(),
            "caminho já proposto"
        );

        let outro_id = ALFA.replace("01JH8K3Q7M2X9V4T6B5N0ZRWDA", "01JH8K3Q7M2X9V4T6B5N0ZRWDB");
        assert!(store.propose_update(&agent(), "", &alfa_id(), &outro_id).is_err(), "não pode trocar o ID");
        assert!(store.propose_update(&ana(), "", &alfa_id(), ALFA).is_err(), "proposta que não muda nada");
    }

    #[test]
    fn busca_por_comeco_do_id() {
        let (_tmp, store) = vault();
        let a = store.propose_create(&agent(), "", "notes/b.md", &new_note_text("B")).unwrap();
        let b = store.propose_create(&agent(), "", "notes/c.md", &new_note_text("C")).unwrap();
        assert_eq!(store.get(&a.id.to_lowercase()).unwrap().id, a.id);
        assert_eq!(store.get(&b.id).unwrap().id, b.id);
        assert!(matches!(store.get(&a.id[..4]), Err(Error::ProposalAmbiguous(_))));
        assert!(matches!(store.get("ZZZZZZ"), Err(Error::ProposalNotFound(_))));
        assert!(matches!(store.get("01"), Err(Error::ProposalNotFound(_))), "prefixo curto demais");
    }

    #[test]
    fn marcacao_de_revisao_mexe_so_no_necessario() {
        let with_ai = ALFA
            .replace("tags: [um, dois]\n", "tags: [um, dois]\nai:\n  generated: true\n  review: pending\n");
        let out = set_review(&with_ai, Review::Accepted).unwrap();
        assert_eq!(out, with_ai.replace("review: pending", "review: accepted"));

        let added = set_review(ALFA, Review::Pending).unwrap();
        assert!(
            added.contains("tags: [um, dois]\nai:\n  generated: true\n  review: pending\n---"),
            "{added}"
        );

        let flow = ALFA.replace("tags: [um, dois]\n", "ai: {generated: true}\n");
        let out = set_review(&flow, Review::Accepted).unwrap();
        assert_eq!(Note::parse(&out).unwrap().meta.ai.unwrap().review, Some(Review::Accepted));
    }

    #[test]
    fn humano_propondo_nao_ganha_marcacao_de_ia() {
        let (_tmp, store) = vault();
        let novo = ALFA.replace("original", "humano");
        let p = store.propose_update(&ana(), "", &alfa_id(), &novo).unwrap();
        assert_eq!(p.change.content(), novo);
    }
}
