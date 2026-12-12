//! Aplicativo desktop do Wikora: a interface (React) chama estes comandos, que usam o mesmo
//! núcleo do terminal (`wikora-core` e `wikora-index`) diretamente, sem servidor no meio.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use wikora_core::{
    AuditEntry, AuditLog, Note, NoteId, NoteType, ProposalStore, init_vault, is_vault, local_author, slugify,
};
use wikora_index::{Index, NoteRow};

type CmdResult<T> = Result<T, String>;

/// Marcador devolvido quando a pasta escolhida ainda não é um cofre (a interface oferece criar).
const NOT_A_VAULT: &str = "NOT_A_VAULT";

#[derive(Default)]
struct AppState {
    root: Mutex<Option<PathBuf>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultInfo {
    root: String,
    name: String,
    notes: usize,
    links: usize,
    unresolved: usize,
    pending_proposals: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteSummary {
    id: String,
    title: String,
    path: String,
    folder: String,
    kind: String,
    tags: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteFull {
    #[serde(flatten)]
    summary: NoteSummary,
    content: String,
    author: String,
    ai_review: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    id: String,
    title: String,
    path: String,
    snippet: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkInfo {
    rel: String,
    label: String,
    id: String,
    title: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Links {
    outgoing: Vec<LinkInfo>,
    incoming: Vec<LinkInfo>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Settings {
    last_vault: Option<String>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn current_root(state: &State<'_, AppState>) -> CmdResult<PathBuf> {
    state.root.lock().map_err(err)?.clone().ok_or_else(|| "nenhum cofre aberto".to_string())
}

fn fresh_index(root: &Path) -> CmdResult<Index> {
    let mut index = Index::open(root).map_err(err)?;
    index.ensure_fresh(root).map_err(err)?;
    Ok(index)
}

fn summary(row: NoteRow) -> NoteSummary {
    let folder = row.path.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_default();
    NoteSummary { id: row.id, title: row.title, path: row.path, folder, kind: row.kind, tags: row.tags }
}

fn vault_info(root: &Path) -> CmdResult<VaultInfo> {
    let stats = fresh_index(root)?.stats().map_err(err)?;
    let pending = ProposalStore::for_vault(root).pending().map_err(err)?.len();
    Ok(VaultInfo {
        root: root.display().to_string(),
        name: root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "cofre".into()),
        notes: stats.notes,
        links: stats.links,
        unresolved: stats.unresolved,
        pending_proposals: pending,
    })
}

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
}

fn load_settings(app: &AppHandle) -> Settings {
    settings_path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_settings(app: &AppHandle, settings: &Settings) {
    if let Some(p) = settings_path(app) {
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(settings) {
            let _ = fs::write(p, text);
        }
    }
}

/// Grava num arquivo temporário e renomeia, para nunca deixar uma nota pela metade.
fn write_atomic(path: &Path, content: &str) -> CmdResult<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", NoteId::new()));
    fs::write(&tmp, content).map_err(|e| format!("não consegui gravar {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("não consegui gravar {}: {e}", path.display())
    })
}

fn audit(root: &Path, action: &str, target: &str) -> CmdResult<()> {
    AuditLog::for_vault(root)
        .append(&AuditEntry::new(local_author().to_string(), action, target, "ok"))
        .map_err(err)
}

/// Abre uma pasta como cofre. Se ela ainda não for um cofre, devolve `NOT_A_VAULT`, a menos que
/// `create` seja verdadeiro (aí cria o cofre com as notas de boas-vindas).
#[tauri::command]
fn open_vault(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    create: bool,
) -> CmdResult<VaultInfo> {
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(format!("a pasta {path} não existe"));
    }
    if !is_vault(&root) {
        if !create {
            return Err(NOT_A_VAULT.into());
        }
        init_vault(&root, &local_author()).map_err(err)?;
    }
    let info = vault_info(&root)?;
    *state.root.lock().map_err(err)? = Some(root);
    save_settings(&app, &Settings { last_vault: Some(path) });
    Ok(info)
}

/// Cofre aberto (ou o último usado, se ainda existir).
#[tauri::command]
fn current_vault(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Option<VaultInfo>> {
    let mut guard = state.root.lock().map_err(err)?;
    if guard.is_none() {
        if let Some(last) = load_settings(&app).last_vault.map(PathBuf::from) {
            if is_vault(&last) {
                *guard = Some(last);
            }
        }
    }
    match guard.as_ref() {
        Some(root) => vault_info(root).map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
fn list_notes(state: State<'_, AppState>) -> CmdResult<Vec<NoteSummary>> {
    let root = current_root(&state)?;
    Ok(fresh_index(&root)?.notes().map_err(err)?.into_iter().map(summary).collect())
}

#[tauri::command]
fn read_note(state: State<'_, AppState>, id: String) -> CmdResult<NoteFull> {
    let root = current_root(&state)?;
    let row = fresh_index(&root)?.get(&id).map_err(err)?.ok_or("nota não encontrada")?;
    let content = fs::read_to_string(root.join(&row.path)).map_err(err)?;
    let note = Note::parse(&content).ok();
    Ok(NoteFull {
        author: note.as_ref().map(|n| n.meta.author.to_string()).unwrap_or_default(),
        ai_review: note
            .as_ref()
            .and_then(|n| n.meta.ai.as_ref())
            .and_then(|a| a.review)
            .map(|r| format!("{r:?}").to_lowercase()),
        summary: summary(row),
        content,
    })
}

/// Salva a edição de uma pessoa. O conteúdo precisa continuar sendo uma nota válida e com o
/// mesmo ID.
#[tauri::command]
fn save_note(state: State<'_, AppState>, id: String, content: String) -> CmdResult<NoteSummary> {
    let root = current_root(&state)?;
    let index = fresh_index(&root)?;
    let row = index.get(&id).map_err(err)?.ok_or("nota não encontrada")?;
    let note = Note::parse(&content).map_err(|e| format!("a nota não foi salva: {e}"))?;
    if note.meta.id.as_str() != row.id {
        return Err("a nota não foi salva: o id do frontmatter não pode mudar".into());
    }
    write_atomic(&root.join(&row.path), &content)?;
    audit(&root, "edit", &row.path)?;
    let row = fresh_index(&root)?.get(&id).map_err(err)?.ok_or("nota não encontrada depois de salvar")?;
    Ok(summary(row))
}

#[tauri::command]
fn create_note(state: State<'_, AppState>, title: String) -> CmdResult<NoteSummary> {
    let root = current_root(&state)?;
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("o título não pode ser vazio".into());
    }
    let index = fresh_index(&root)?;
    if !index.resolve(&title).map_err(err)?.is_empty() {
        return Err(format!("já existe uma nota com o título “{title}”"));
    }
    let note = Note::new(&title, NoteType::Note, local_author(), format!("# {title}\n\n"));
    let rel = ProposalStore::for_vault(&root).free_note_path("notes", &slugify(&title)).map_err(err)?;
    let path = root.join(&rel);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(err)?;
    }
    write_atomic(&path, &note.render().map_err(err)?)?;
    audit(&root, "create", &rel)?;
    let row = fresh_index(&root)?
        .get(note.meta.id.as_str())
        .map_err(err)?
        .ok_or("nota criada não apareceu no índice")?;
    Ok(summary(row))
}

#[tauri::command]
fn search(state: State<'_, AppState>, query: String, limit: Option<usize>) -> CmdResult<Vec<Hit>> {
    let root = current_root(&state)?;
    let hits = fresh_index(&root)?.search(&query, limit.unwrap_or(20)).map_err(err)?;
    Ok(hits.into_iter().map(|h| Hit { id: h.id, title: h.title, path: h.path, snippet: h.snippet }).collect())
}

#[tauri::command]
fn note_links(state: State<'_, AppState>, id: String) -> CmdResult<Links> {
    let root = current_root(&state)?;
    let index = fresh_index(&root)?;
    let to_info = |rows: Vec<wikora_index::LinkRow>| {
        rows.into_iter()
            .map(|l| LinkInfo {
                rel: l.rel.as_str().into(),
                label: l.rel.label_pt().into(),
                id: l.other_id,
                title: l.other_title,
            })
            .collect::<Vec<_>>()
    };
    Ok(Links {
        outgoing: to_info(index.outgoing(&id).map_err(err)?),
        incoming: to_info(index.backlinks(&id).map_err(err)?),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            open_vault,
            current_vault,
            list_notes,
            read_note,
            save_note,
            create_note,
            search,
            note_links
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Wikora");
}
