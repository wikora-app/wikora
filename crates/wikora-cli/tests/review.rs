//! Testes de ponta a ponta das propostas, da revisão e da auditoria.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use wikora_core::{Note, Review};

fn wikora(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wikora"))
        .args(args)
        .current_dir(dir)
        .env("WIKORA_AUTHOR", "human:revisora")
        .env_remove("WIKORA_AGENT")
        .output()
        .expect("o binário wikora deve rodar")
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let o = wikora(dir, args);
    assert!(o.status.success(), "wikora {args:?} falhou:\n{}", text(&o));
    text(&o)
}

/// ID da proposta impresso por `wikora propose ...`.
fn proposal_id(out: &str) -> String {
    out.lines()
        .find_map(|l| l.strip_prefix("Proposta criada: "))
        .and_then(|l| l.split_whitespace().next())
        .expect("a saída deve trazer o ID da proposta")
        .to_string()
}

fn new_vault() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    ok(tmp.path(), &["init"]);
    tmp
}

#[test]
fn agente_propoe_nota_nova_e_humano_aceita() {
    let tmp = new_vault();
    let root = tmp.path();
    let out = ok(
        root,
        &[
            "propose",
            "new",
            "Ideia do agente",
            "--as",
            "agent:bot",
            "--tags",
            "ia",
            "--body",
            "Ligada a [[Links tipados]].",
            "--summary",
            "conecta as notas",
        ],
    );
    let id = proposal_id(&out);
    assert!(!root.join("notes/ideia-do-agente.md").exists(), "nada é gravado antes de aceitar");

    let list = ok(root, &["review"]);
    assert!(
        list.contains("1 proposta(s) pendente(s)")
            && list.contains("agent:bot")
            && list.contains("“Ideia do agente”"),
        "{list}"
    );
    assert!(list.contains("conecta as notas"), "{list}");

    let show = ok(root, &["review", "show", &id[..12]]);
    assert!(show.contains("+title: Ideia do agente") && show.contains("+  review: pending"), "{show}");
    assert!(show.contains("Ação: criar notes/ideia-do-agente.md"), "{show}");

    let acc = ok(root, &["review", "accept", &id]);
    assert!(acc.contains("Proposta aceita"), "{acc}");
    let note = Note::parse(&fs::read_to_string(root.join("notes/ideia-do-agente.md")).unwrap()).unwrap();
    assert_eq!(note.meta.ai.unwrap().review, Some(Review::Accepted));
    assert!(
        ok(root, &["search", "ideia", "agente"]).contains("Ideia do agente"),
        "o índice vê a nota aceita"
    );
    assert!(ok(root, &["review"]).contains("Nenhuma proposta pendente"));

    let log = ok(root, &["audit"]);
    let accept_line = log.lines().position(|l| l.contains("human:revisora  accept  applied")).expect(&log);
    let propose_line = log.lines().position(|l| l.contains("agent:bot  propose  pending")).expect(&log);
    assert!(accept_line < propose_line, "o mais recente aparece primeiro:\n{log}");
}

#[test]
fn edicao_proposta_mostra_diff_e_detecta_conflito() {
    let tmp = new_vault();
    let root = tmp.path();
    let mut child = Command::new(env!("CARGO_BIN_EXE_wikora"))
        .args(["propose", "edit", "Links tipados", "--body-file", "-", "--as", "agent:bot"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all("# Links tipados\n\nVersão nova escrita pelo agente.\n".as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", text(&out));
    let id = proposal_id(&text(&out));

    let show = ok(root, &["review", "show", &id]);
    assert!(show.contains("+Versão nova escrita pelo agente.") && show.contains("-Relações:"), "{show}");
    assert!(!show.contains("-title:"), "o frontmatter é mantido: {show}");

    let file = root.join("notes/links-tipados.md");
    let original = fs::read_to_string(&file).unwrap();
    fs::write(&file, original.replace("Esta nota faz", "Editado à mão: esta nota faz")).unwrap();
    let conflict = wikora(root, &["review", "accept", &id]);
    assert_eq!(conflict.status.code(), Some(2), "{}", text(&conflict));
    assert!(
        text(&conflict).contains("a nota mudou depois da proposta") && text(&conflict).contains("--force"),
        "{}",
        text(&conflict)
    );

    ok(root, &["review", "accept", &id, "--force"]);
    let now = fs::read_to_string(&file).unwrap();
    assert!(now.contains("Versão nova escrita pelo agente.") && now.contains("review: accepted"), "{now}");
    assert!(ok(root, &["audit"]).contains("accept  conflict"));
}

#[test]
fn rejeitar_guarda_o_motivo_e_nao_muda_nada() {
    let tmp = new_vault();
    let root = tmp.path();
    let file = root.join("notes/bem-vindo-ao-wikora.md");
    let before = fs::read_to_string(&file).unwrap();
    let id = proposal_id(&ok(root, &["propose", "edit", "Bem-vindo ao Wikora", "--body", "Texto trocado."]));
    let out = ok(root, &["review", "reject", &id, "--reason", "prefiro o texto atual"]);
    assert!(out.contains("Nada foi alterado"), "{out}");
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
    let log = ok(root, &["audit", "--limit", "1"]);
    assert!(log.contains("reject  rejected") && log.contains("prefiro o texto atual"), "{log}");
    assert!(log.contains("agent:cli") || ok(root, &["audit"]).contains("agent:cli"), "o padrão é agent:cli");
}

#[test]
fn erros_de_revisao_sao_claros() {
    let tmp = new_vault();
    let root = tmp.path();
    let missing = wikora(root, &["review", "accept", "ZZZZZZZZ"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(text(&missing).contains("nenhuma proposta pendente"), "{}", text(&missing));

    let dup = wikora(root, &["propose", "new", "Links tipados", "--body", "x"]);
    assert_eq!(dup.status.code(), Some(2));
    assert!(text(&dup).contains("já existe uma nota com o título"), "{}", text(&dup));

    let no_body = wikora(root, &["propose", "edit", "Links tipados"]);
    assert!(text(&no_body).contains("--body"), "{}", text(&no_body));

    let bad_actor = wikora(root, &["propose", "new", "X", "--as", "robo"]);
    assert!(text(&bad_actor).contains("autor inválido"), "{}", text(&bad_actor));
}

#[test]
fn criar_nota_direto_tambem_vai_para_a_auditoria() {
    let tmp = new_vault();
    ok(tmp.path(), &["new", "Anotação rápida"]);
    let log = ok(tmp.path(), &["audit"]);
    assert!(log.contains("human:revisora  create  ok  notes/anotacao-rapida.md"), "{log}");
}
