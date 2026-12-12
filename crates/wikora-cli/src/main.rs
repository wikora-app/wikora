//! `wikora`: linha de comando do Wikora.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::{Parser, Subcommand};
use wikora_core::{
    AuditEntry, AuditLog, Author, Note, NoteId, NoteType, ProposalStore, Severity, Vault, frontmatter,
    list_note_files,
};
use wikora_index::{DATA_DIR, Freshness, Index};

#[derive(Parser)]
#[command(
    name = "wikora",
    version,
    about = "Wikora: base de conhecimento para humanos e agentes de IA",
    after_help = "Exemplos:\n  wikora init meu-cofre\n  wikora new \"Escolha da stack\" --type decision --tags arquitetura\n  wikora search conexao agentes\n  wikora links \"Escolha da stack\"\n  wikora lint"
)]
struct Cli {
    /// Pasta do cofre. Sem esta opção, procura um cofre a partir da pasta atual.
    #[arg(long, global = true, value_name = "PASTA")]
    vault: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Cria um cofre novo (pastas notes/, raw/ e .wikora/, com duas notas de boas-vindas)
    Init {
        /// Pasta onde criar o cofre
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Cria uma nota nova em notes/
    New {
        /// Título da nota
        title: String,
        /// Tipo: note, person, project, decision, source, task ou memory
        #[arg(long = "type", default_value = "note")]
        kind: String,
        /// Tags separadas por vírgula
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
        /// Autor no formato human:<nome> ou agent:<nome> (padrão: WIKORA_AUTHOR ou seu usuário)
        #[arg(long)]
        author: Option<String>,
        /// Subpasta do cofre onde criar a nota
        #[arg(long, default_value = "notes")]
        dir: PathBuf,
    },
    /// Verifica a saúde do cofre: links quebrados, notas órfãs, contradições e mais
    Lint,
    /// Reconstrói o índice de busca
    Reindex,
    /// Busca notas por texto (ignora acentos e aceita começo de palavra)
    Search {
        /// O que buscar
        #[arg(required = true)]
        query: Vec<String>,
        /// Número máximo de resultados
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Mostra os links que saem e que chegam numa nota
    Links {
        /// Título ou ID da nota
        #[arg(required = true)]
        note: Vec<String>,
    },
    /// Mostra um resumo do cofre
    Status,
    /// Propõe uma mudança para revisão, como um agente faria (nada é gravado até alguém aceitar)
    Propose {
        #[command(subcommand)]
        action: ProposeCmd,
    },
    /// Revisa propostas: lista as pendentes, mostra o diff, aceita ou rejeita
    Review {
        #[command(subcommand)]
        action: Option<ReviewCmd>,
    },
    /// Mostra o log de auditoria, do mais recente para o mais antigo
    Audit {
        /// Número máximo de entradas
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
}

#[derive(Subcommand)]
enum ProposeCmd {
    /// Propõe criar uma nota nova
    New {
        /// Título da nota
        title: String,
        /// Tipo: note, person, project, decision, source, task ou memory
        #[arg(long = "type", default_value = "note")]
        kind: String,
        /// Tags separadas por vírgula
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
        /// Corpo da nota (Markdown)
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        /// Arquivo com o corpo da nota (`-` lê da entrada padrão)
        #[arg(long, value_name = "ARQUIVO")]
        body_file: Option<PathBuf>,
        /// Quem propõe (padrão: WIKORA_AGENT ou agent:cli)
        #[arg(long = "as", value_name = "AUTOR")]
        actor: Option<String>,
        /// Por que a mudança é proposta
        #[arg(long, default_value = "")]
        summary: String,
    },
    /// Propõe trocar o corpo de uma nota existente (o frontmatter é mantido)
    Edit {
        /// Título ou ID da nota
        note: String,
        /// Novo corpo da nota (Markdown)
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        /// Arquivo com o novo corpo (`-` lê da entrada padrão)
        #[arg(long, value_name = "ARQUIVO")]
        body_file: Option<PathBuf>,
        /// Quem propõe (padrão: WIKORA_AGENT ou agent:cli)
        #[arg(long = "as", value_name = "AUTOR")]
        actor: Option<String>,
        /// Por que a mudança é proposta
        #[arg(long, default_value = "")]
        summary: String,
    },
}

#[derive(Subcommand)]
enum ReviewCmd {
    /// Lista as propostas pendentes (é o padrão de `wikora review`)
    List,
    /// Mostra uma proposta e o diff do que ela muda
    Show {
        /// ID da proposta (ou o começo dele)
        id: String,
    },
    /// Aceita a proposta e aplica a mudança no cofre
    Accept {
        /// ID da proposta (ou o começo dele)
        id: String,
        /// Aplica mesmo que a nota tenha mudado depois da proposta
        #[arg(long)]
        force: bool,
    },
    /// Rejeita a proposta sem mexer no cofre
    Reject {
        /// ID da proposta (ou o começo dele)
        id: String,
        /// Motivo da rejeição (fica no log de auditoria)
        #[arg(long)]
        reason: Option<String>,
    },
}

type CmdResult = Result<u8, String>;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(msg) => {
            eprintln!("erro: {msg}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> CmdResult {
    match cli.cmd {
        Cmd::Init { dir } => init(&dir),
        Cmd::New { title, kind, tags, author, dir } => {
            new_note(&vault_root(&cli.vault, true)?, &title, &kind, tags, author, &dir)
        }
        Cmd::Lint => lint(&vault_root(&cli.vault, false)?),
        Cmd::Reindex => reindex(&vault_root(&cli.vault, true)?),
        Cmd::Search { query, limit } => search(&vault_root(&cli.vault, true)?, &query.join(" "), limit),
        Cmd::Links { note } => links(&vault_root(&cli.vault, true)?, &note.join(" ")),
        Cmd::Status => status(&vault_root(&cli.vault, true)?),
        Cmd::Propose { action } => propose(&vault_root(&cli.vault, true)?, action),
        Cmd::Review { action } => review(&vault_root(&cli.vault, true)?, action.unwrap_or(ReviewCmd::List)),
        Cmd::Audit { limit } => audit(&vault_root(&cli.vault, true)?, limit),
    }
}

/// Descobre a raiz do cofre: a opção `--vault`, ou a primeira pasta (a partir da atual, subindo)
/// que tenha `.wikora/`.
fn vault_root(explicit: &Option<PathBuf>, require_vault: bool) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        if !p.is_dir() {
            return Err(format!("a pasta {} não existe", p.display()));
        }
        if require_vault && !p.join(DATA_DIR).is_dir() {
            return Err(format!(
                "{} não é um cofre do Wikora (falta a pasta {DATA_DIR}/). Rode `wikora init {}` para criar.",
                p.display(),
                p.display()
            ));
        }
        return Ok(p.clone());
    }
    let cwd = env::current_dir().map_err(|e| format!("não consegui ler a pasta atual: {e}"))?;
    let mut dir = Some(cwd.as_path());
    while let Some(d) = dir {
        if d.join(DATA_DIR).is_dir() {
            return Ok(d.to_path_buf());
        }
        dir = d.parent();
    }
    if require_vault {
        Err("nenhum cofre do Wikora encontrado aqui nem nas pastas acima. Rode `wikora init` para criar um, ou use --vault <PASTA>.".into())
    } else {
        Ok(cwd)
    }
}

fn init(dir: &Path) -> CmdResult {
    let data = dir.join(DATA_DIR);
    if data.join("config.toml").exists() {
        println!("{} já é um cofre do Wikora. Nada foi alterado.", dir.display());
        return Ok(0);
    }
    for sub in ["notes", "raw", DATA_DIR] {
        fs::create_dir_all(dir.join(sub))
            .map_err(|e| format!("não consegui criar {}: {e}", dir.join(sub).display()))?;
    }
    write(&data.join("config.toml"), "# Configuração do cofre Wikora\nversion = 1\n")?;
    write(&data.join(".gitignore"), "# O índice é reconstruído a partir das notas\nindex.db\nindex.db-*\n")?;

    let mut created = Vec::new();
    if list_note_files(dir).map_err(|e| e.to_string())?.is_empty() {
        let author = resolve_author(None)?;
        let welcome = Note::new(
            "Bem-vindo ao Wikora",
            NoteType::Note,
            author.clone(),
            "# Bem-vindo ao Wikora\n\nEste é o seu cofre. Cada nota é um arquivo `.md` na pasta `notes/`, e você pode editá-las em qualquer editor.\n\n- Para ligar ideias com significado, veja [[depends-on::Links tipados]].\n- Material bruto (PDFs, artigos, transcrições) vai em `raw/`.\n- Comandos úteis: `wikora new`, `wikora search`, `wikora links` e `wikora lint`.\n",
        );
        let typed = Note::new(
            "Links tipados",
            NoteType::Note,
            author,
            "# Links tipados\n\nAlém do link simples entre colchetes duplos, você pode dizer **como** as notas se relacionam, escrevendo a relação antes do título, por exemplo `depends-on::Outra nota`.\n\nRelações: `related`, `depends-on`, `supports`, `contradicts`, `derived-from`, `part-of`, `supersedes` e `answers`.\n\nEsta nota faz [[part-of::Bem-vindo ao Wikora]].\n",
        );
        for (note, file) in [(welcome, "bem-vindo-ao-wikora.md"), (typed, "links-tipados.md")] {
            let path = dir.join("notes").join(file);
            write(&path, &note.render().map_err(|e| e.to_string())?)?;
            created.push(path);
        }
    }

    println!("Cofre criado em {}", dir.display());
    for p in &created {
        println!("  nota: {}", p.strip_prefix(dir).unwrap_or(p).display());
    }
    println!(
        "\nPróximos passos:\n  wikora new \"Minha primeira nota\"\n  wikora search wikora\n  wikora lint"
    );
    Ok(0)
}

fn new_note(
    root: &Path,
    title: &str,
    kind: &str,
    tags: Vec<String>,
    author: Option<String>,
    dir: &Path,
) -> CmdResult {
    let title = title.trim();
    if title.is_empty() {
        return Err("o título não pode ser vazio".into());
    }
    if dir.is_absolute() || dir.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("--dir precisa ser uma subpasta do cofre (sem caminho absoluto nem `..`)".into());
    }
    let kind: NoteType = kind.parse().map_err(|e: wikora_core::Error| e.to_string())?;
    let author = resolve_author(author)?;

    let mut index = open_fresh(root)?.0;
    if !index.resolve(title).map_err(|e| e.to_string())?.is_empty() {
        return Err(format!(
            "já existe uma nota com o título “{title}”. Títulos repetidos deixam os links ambíguos."
        ));
    }

    let actor = author.to_string();
    let mut note = Note::new(title, kind, author, format!("# {title}\n\n"));
    note.meta.tags = clean_tags(tags);
    let folder = root.join(dir);
    fs::create_dir_all(&folder).map_err(|e| format!("não consegui criar {}: {e}", folder.display()))?;
    let path = unique_path(&folder, &slugify(title));
    write(&path, &note.render().map_err(|e| e.to_string())?)?;
    let rel = path.strip_prefix(root).unwrap_or(&path).display().to_string();
    AuditLog::for_vault(root).append(&AuditEntry::new(actor, "create", &rel, "ok")).map_err(err)?;
    let _ = index.ensure_fresh(root);
    println!("Nota criada: {rel}");
    println!("  id: {}", note.meta.id);
    Ok(0)
}

fn lint(root: &Path) -> CmdResult {
    let vault = Vault::open(root).map_err(|e| e.to_string())?;
    let diags = vault.lint();
    if diags.is_empty() {
        println!("Tudo certo: {} nota(s), nenhum problema encontrado.", vault.notes.len());
        return Ok(0);
    }
    let (mut errors, mut warnings, mut infos) = (0, 0, 0);
    for d in &diags {
        let label = match d.severity {
            Severity::Error => {
                errors += 1;
                "erro "
            }
            Severity::Warning => {
                warnings += 1;
                "aviso"
            }
            Severity::Info => {
                infos += 1;
                "info "
            }
        };
        let place = d.path.as_ref().map(|p| format!("{}: ", p.display())).unwrap_or_default();
        println!("{label} [{}] {place}{}", d.code, d.message);
    }
    println!(
        "\n{} nota(s) · {errors} erro(s) · {warnings} aviso(s) · {infos} observação(ões)",
        vault.notes.len()
    );
    Ok(if errors > 0 { 1 } else { 0 })
}

fn reindex(root: &Path) -> CmdResult {
    let start = Instant::now();
    let mut index = Index::open(root).map_err(|e| e.to_string())?;
    let s = index.rebuild_from_disk(root).map_err(|e| e.to_string())?;
    println!(
        "Índice reconstruído: {} nota(s), {} link(s), {} não resolvido(s) em {} ms",
        s.notes,
        s.links,
        s.unresolved,
        start.elapsed().as_millis()
    );
    Ok(0)
}

fn search(root: &Path, query: &str, limit: usize) -> CmdResult {
    let (index, _) = open_fresh(root)?;
    let hits = index.search(query, limit).map_err(|e| e.to_string())?;
    if hits.is_empty() {
        println!("Nada encontrado para “{query}”.");
        return Ok(0);
    }
    for (i, h) in hits.iter().enumerate() {
        println!("{}. {}  ({})", i + 1, h.title, h.path);
        println!("   {}", h.snippet.trim());
    }
    Ok(0)
}

fn links(root: &Path, ident: &str) -> CmdResult {
    let (index, _) = open_fresh(root)?;
    let found = index.resolve(ident).map_err(|e| e.to_string())?;
    let note = match found.as_slice() {
        [] => return Err(format!("nenhuma nota com o título ou ID “{ident}”")),
        [one] => one,
        many => {
            println!("Há {} notas com o título “{ident}”. Use o ID:", many.len());
            for n in many {
                println!("  {}  {}", n.id, n.path);
            }
            return Ok(1);
        }
    };
    println!("{}  ({})", note.title, note.path);
    let out = index.outgoing(&note.id).map_err(|e| e.to_string())?;
    let inn = index.backlinks(&note.id).map_err(|e| e.to_string())?;
    println!("Sai para:");
    if out.is_empty() {
        println!("  (nenhum link)");
    }
    for l in &out {
        println!("  → {:<12} {}", l.rel.label_pt(), l.other_title);
    }
    println!("Recebe de:");
    if inn.is_empty() {
        println!("  (nenhum link)");
    }
    for l in &inn {
        println!("  ← {:<12} {}", l.rel.label_pt(), l.other_title);
    }
    Ok(0)
}

fn status(root: &Path) -> CmdResult {
    let (index, fresh) = open_fresh(root)?;
    let s = index.stats().map_err(|e| e.to_string())?;
    println!("Cofre: {}", root.display());
    println!("Notas: {}", s.notes);
    println!("Links: {} ({} não resolvido(s))", s.links, s.unresolved);
    println!(
        "Índice: {}",
        match fresh {
            Freshness::Fresh => "já estava atualizado",
            Freshness::Rebuilt => "atualizado agora",
        }
    );
    Ok(0)
}

fn propose(root: &Path, action: ProposeCmd) -> CmdResult {
    let store = ProposalStore::for_vault(root);
    let p = match action {
        ProposeCmd::New { title, kind, tags, body, body_file, actor, summary } => {
            let title = title.trim().to_string();
            if title.is_empty() {
                return Err("o título não pode ser vazio".into());
            }
            let kind: NoteType = kind.parse().map_err(err)?;
            let actor = resolve_actor(actor)?;
            let body = read_body(body, body_file)?.filter(|b| !b.trim().is_empty());
            let mut note =
                Note::new(&title, kind, actor.clone(), body.unwrap_or_else(|| format!("# {title}\n\n")));
            note.meta.tags = clean_tags(tags);
            let content = note.render().map_err(err)?;
            let rel = free_note_path(root, &store, &slugify(&title))?;
            store.propose_create(&actor, &summary, &rel, &content).map_err(err)?
        }
        ProposeCmd::Edit { note, body, body_file, actor, summary } => {
            let actor = resolve_actor(actor)?;
            let body = read_body(body, body_file)?.ok_or("informe o novo corpo com --body ou --body-file")?;
            let (index, _) = open_fresh(root)?;
            let row = one_note(&index, &note)?;
            let abs = root.join(&row.path);
            let current =
                fs::read_to_string(&abs).map_err(|e| format!("não consegui ler {}: {e}", abs.display()))?;
            let (_, old_body) = frontmatter::split(&current).map_err(err)?;
            let offset = old_body.as_ptr() as usize - current.as_ptr() as usize;
            let mut new_body = body;
            if !new_body.starts_with('\n') {
                new_body.insert(0, '\n');
            }
            if !new_body.ends_with('\n') {
                new_body.push('\n');
            }
            let content = format!("{}{new_body}", &current[..offset]);
            let id = NoteId::parse(&row.id).map_err(err)?;
            store.propose_update(&actor, &summary, &id, &content).map_err(err)?
        }
    };
    println!("Proposta criada: {} ({} {})", p.id, p.change.label_pt(), p.change.path());
    println!("Nada foi gravado no cofre ainda. Revise com: wikora review show {}", short(&p.id));
    Ok(0)
}

fn review(root: &Path, action: ReviewCmd) -> CmdResult {
    let store = ProposalStore::for_vault(root);
    match action {
        ReviewCmd::List => {
            let pending = store.pending().map_err(err)?;
            if pending.is_empty() {
                println!("Nenhuma proposta pendente.");
                return Ok(0);
            }
            println!("{} proposta(s) pendente(s):", pending.len());
            for p in &pending {
                let summary =
                    if p.summary.is_empty() { String::new() } else { format!(" — {}", p.summary) };
                println!(
                    "  {}  {}  {} {}  “{}”{summary}",
                    short(&p.id),
                    p.actor,
                    p.change.label_pt(),
                    p.change.path(),
                    p.title().unwrap_or_default()
                );
            }
            println!("\nVeja o que muda com: wikora review show <id>");
        }
        ReviewCmd::Show { id } => {
            let p = store.get(&id).map_err(err)?;
            println!("Proposta {}  ({})", p.id, p.status.label_pt());
            println!("De: {} · em {}", p.actor, p.created);
            if !p.summary.is_empty() {
                println!("Resumo: {}", p.summary);
            }
            println!(
                "Ação: {} {}  “{}”\n",
                p.change.label_pt(),
                p.change.path(),
                p.title().unwrap_or_default()
            );
            let d = store.diff(&p, 3).map_err(err)?;
            print!("{}", if d.is_empty() { "(sem diferenças)\n".to_string() } else { d });
            println!(
                "\nAceitar: wikora review accept {0} · Rejeitar: wikora review reject {0}",
                short(&p.id)
            );
        }
        ReviewCmd::Accept { id, force } => {
            let by = resolve_author(None)?;
            let p = store.accept(&id, &by, force).map_err(|e| match e {
                wikora_core::Error::Conflict(m) => {
                    format!("{m}. Para aplicar mesmo assim: wikora review accept {id} --force")
                }
                other => other.to_string(),
            })?;
            let _ = open_fresh(root);
            println!("Proposta aceita: {} ({} {})", short(&p.id), p.change.label_pt(), p.change.path());
        }
        ReviewCmd::Reject { id, reason } => {
            let by = resolve_author(None)?;
            let p = store.reject(&id, &by, reason.as_deref()).map_err(err)?;
            println!("Proposta rejeitada: {}. Nada foi alterado no cofre.", short(&p.id));
        }
    }
    Ok(0)
}

fn audit(root: &Path, limit: usize) -> CmdResult {
    let entries = AuditLog::for_vault(root).recent(limit).map_err(err)?;
    if entries.is_empty() {
        println!("O log de auditoria está vazio.");
        return Ok(0);
    }
    for e in &entries {
        let prop = e.proposal_id.as_deref().map(|p| format!("  (proposta {})", short(p))).unwrap_or_default();
        let detail = e.detail.as_deref().map(|d| format!(" — {d}")).unwrap_or_default();
        println!("{}  {}  {}  {}  {}{prop}{detail}", e.ts, e.actor, e.action, e.result, e.target);
    }
    Ok(0)
}

/// Nota única pelo título ou ID, com mensagens claras quando não há ou há várias.
fn one_note(index: &Index, ident: &str) -> Result<wikora_index::NoteRow, String> {
    let mut found = index.resolve(ident).map_err(err)?;
    match found.len() {
        0 => Err(format!("nenhuma nota com o título ou ID “{ident}”")),
        1 => Ok(found.remove(0)),
        n => Err(format!(
            "há {n} notas com o título “{ident}”; use o ID: {}",
            found.iter().map(|r| r.id.as_str()).collect::<Vec<_>>().join(", ")
        )),
    }
}

/// Caminho livre para uma nota nova: nem existe no disco nem já foi proposto.
fn free_note_path(root: &Path, store: &ProposalStore, slug: &str) -> Result<String, String> {
    let taken: Vec<String> =
        store.pending().map_err(err)?.iter().map(|p| p.change.path().to_string()).collect();
    let mut i = 1;
    loop {
        let rel = if i == 1 { format!("notes/{slug}.md") } else { format!("notes/{slug}-{i}.md") };
        if !root.join(&rel).exists() && !taken.contains(&rel) {
            return Ok(rel);
        }
        i += 1;
    }
}

fn read_body(body: Option<String>, file: Option<PathBuf>) -> Result<Option<String>, String> {
    if body.is_some() {
        return Ok(body);
    }
    match file {
        None => Ok(None),
        Some(p) if p.as_os_str() == "-" => {
            let mut s = String::new();
            std::io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| format!("não consegui ler a entrada padrão: {e}"))?;
            Ok(Some(s))
        }
        Some(p) => {
            fs::read_to_string(&p).map(Some).map_err(|e| format!("não consegui ler {}: {e}", p.display()))
        }
    }
}

fn resolve_actor(explicit: Option<String>) -> Result<Author, String> {
    explicit
        .or_else(|| env::var("WIKORA_AGENT").ok())
        .unwrap_or_else(|| "agent:cli".to_string())
        .parse::<Author>()
        .map_err(err)
}

fn clean_tags(tags: Vec<String>) -> Vec<String> {
    tags.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()
}

/// Começo do ID, suficiente para digitar nos comandos.
fn short(id: &str) -> &str {
    &id[..id.len().min(12)]
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn open_fresh(root: &Path) -> Result<(Index, Freshness), String> {
    let mut index = Index::open(root).map_err(|e| e.to_string())?;
    let fresh = index.ensure_fresh(root).map_err(|e| e.to_string())?;
    Ok((index, fresh))
}

fn resolve_author(explicit: Option<String>) -> Result<Author, String> {
    let raw = explicit.or_else(|| env::var("WIKORA_AUTHOR").ok()).unwrap_or_else(|| {
        let user = env::var("USER").or_else(|_| env::var("USERNAME")).unwrap_or_default();
        let user: String =
            user.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == '.').collect();
        format!("human:{}", if user.is_empty() { "anon".to_string() } else { user })
    });
    raw.parse::<Author>().map_err(|e| e.to_string())
}

fn write(path: &Path, content: &str) -> Result<(), String> {
    fs::write(path, content).map_err(|e| format!("não consegui gravar {}: {e}", path.display()))
}

fn unique_path(dir: &Path, slug: &str) -> PathBuf {
    let mut path = dir.join(format!("{slug}.md"));
    let mut i = 2;
    while path.exists() {
        path = dir.join(format!("{slug}-{i}.md"));
        i += 1;
    }
    path
}

/// Nome de arquivo a partir do título: minúsculas, sem acentos, palavras separadas por `-`.
fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in title.chars().map(fold_accent) {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let slug: String = out.trim_end_matches('-').chars().take(80).collect();
    let slug = slug.trim_end_matches('-').to_string();
    if slug.is_empty() { "nota".into() } else { slug }
}

fn fold_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_sem_acentos_e_pontuacao() {
        assert_eq!(slugify("Reunião de Planejamento: 2026!"), "reuniao-de-planejamento-2026");
        assert_eq!(slugify("  Ação & Reação  "), "acao-reacao");
        assert_eq!(slugify("???"), "nota");
        assert!(slugify(&"a".repeat(200)).len() <= 80);
    }

    #[test]
    fn autor_explicito_ou_padrao() {
        assert_eq!(resolve_author(Some("agent:bot".into())).unwrap(), Author::agent("bot"));
        assert!(resolve_author(Some("ninguem".into())).is_err());
    }
}
