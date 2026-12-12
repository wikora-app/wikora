//! Testes de ponta a ponta do comando `wikora`.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use wikora_core::{Note, NoteType};

fn wikora(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wikora"))
        .args(args)
        .current_dir(dir)
        .env("WIKORA_AUTHOR", "human:teste")
        .output()
        .expect("o binário wikora deve rodar")
}

fn text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn new_vault() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let o = wikora(tmp.path(), &["init"]);
    assert!(o.status.success(), "{}", text(&o));
    tmp
}

#[test]
fn init_cria_o_cofre_com_boas_vindas() {
    let tmp = new_vault();
    let root = tmp.path();
    for p in [
        "notes",
        "raw",
        ".wikora/config.toml",
        ".wikora/.gitignore",
        "notes/bem-vindo-ao-wikora.md",
        "notes/links-tipados.md",
    ] {
        assert!(root.join(p).exists(), "{p}");
    }
    let lint = wikora(root, &["lint"]);
    assert_eq!(lint.status.code(), Some(0), "{}", text(&lint));
    assert!(text(&lint).contains("Tudo certo: 2 nota(s)"), "{}", text(&lint));

    let again = wikora(root, &["init"]);
    assert!(again.status.success());
    assert!(text(&again).contains("já é um cofre"));
}

#[test]
fn new_cria_nota_valida_e_recusa_titulo_repetido() {
    let tmp = new_vault();
    let root = tmp.path();
    let o = wikora(root, &["new", "Reunião de Planejamento", "--type", "decision", "--tags", "time, q1"]);
    assert!(o.status.success(), "{}", text(&o));
    let file = root.join("notes/reuniao-de-planejamento.md");
    let note = Note::parse(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(note.meta.title, "Reunião de Planejamento");
    assert_eq!(note.meta.kind, NoteType::Decision);
    assert_eq!(note.meta.tags, vec!["time", "q1"]);
    assert_eq!(note.meta.author.to_string(), "human:teste");

    let dup = wikora(root, &["new", "reunião de planejamento"]);
    assert_eq!(dup.status.code(), Some(2));
    assert!(text(&dup).contains("já existe uma nota"), "{}", text(&dup));

    let bad = wikora(root, &["new", "Fora", "--dir", "../fora"]);
    assert_eq!(bad.status.code(), Some(2));
    let bad_type = wikora(root, &["new", "Outra", "--type", "invento"]);
    assert!(text(&bad_type).contains("tipo de nota desconhecido"), "{}", text(&bad_type));
}

#[test]
fn search_encontra_sem_acentos_e_acompanha_mudancas() {
    let tmp = new_vault();
    let root = tmp.path();
    let o = wikora(root, &["search", "bem", "vindo"]);
    assert!(text(&o).contains("1. Bem-vindo ao Wikora"), "{}", text(&o));

    let none = wikora(root, &["search", "zzzinexistente"]);
    assert!(none.status.success());
    assert!(text(&none).contains("Nada encontrado"));

    fs::write(
        root.join("notes/extra.md"),
        "---\nid: 01JH8K3Q7M2X9V4T6B5N0ZRWDA\ntype: note\ntitle: Caderno de Ideias\ncreated: 2026-12-12T10:00:00Z\nauthor: human:teste\n---\n\nUma ideia sobre fotossíntese.\n",
    )
    .unwrap();
    let found = wikora(root, &["search", "fotossintese"]);
    assert!(
        text(&found).contains("Caderno de Ideias"),
        "o índice deve perceber o arquivo novo: {}",
        text(&found)
    );
}

#[test]
fn links_mostra_saida_e_entrada() {
    let tmp = new_vault();
    let o = wikora(tmp.path(), &["links", "links", "tipados"]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(t.contains("Sai para:") && t.contains("→ parte de"), "{t}");
    assert!(
        t.contains("Recebe de:") && t.contains("← depende de") && t.contains("Bem-vindo ao Wikora"),
        "{t}"
    );

    let missing = wikora(tmp.path(), &["links", "Nada disso"]);
    assert_eq!(missing.status.code(), Some(2));
}

#[test]
fn lint_falha_com_nota_invalida() {
    let tmp = new_vault();
    fs::write(tmp.path().join("notes/quebrada.md"), "---\nid: nao-e-ulid\ntitle: Quebrada\n---\ncorpo\n")
        .unwrap();
    let o = wikora(tmp.path(), &["lint"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("[invalid-note]"), "{}", text(&o));
}

#[test]
fn sem_cofre_explica_o_que_fazer() {
    let tmp = tempfile::tempdir().unwrap();
    let o = wikora(tmp.path(), &["search", "x"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("wikora init"), "{}", text(&o));
}

#[test]
fn opcao_vault_funciona_de_outra_pasta_e_subpastas_acham_o_cofre() {
    let tmp = new_vault();
    let elsewhere = tempfile::tempdir().unwrap();
    let vault = tmp.path().to_str().unwrap();
    let o = wikora(elsewhere.path(), &["--vault", vault, "status"]);
    assert!(text(&o).contains("Notas: 2"), "{}", text(&o));

    let sub = wikora(&tmp.path().join("notes"), &["status"]);
    assert!(text(&sub).contains("Notas: 2"), "{}", text(&sub));
}

#[test]
fn reindex_informa_as_contagens() {
    let tmp = new_vault();
    let o = wikora(tmp.path(), &["reindex"]);
    assert!(text(&o).contains("2 nota(s), 2 link(s), 0 não resolvido(s)"), "{}", text(&o));
}
