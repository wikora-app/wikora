//! Teste de integração: lê o cofre de exemplo em `examples/cofre-demo`.

use std::path::PathBuf;

use wikora_core::{RelType, Severity, Vault};

fn demo() -> Vault {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/cofre-demo");
    Vault::open(root).expect("o cofre de exemplo deve abrir")
}

#[test]
fn le_as_notas_e_ignora_raw_e_arquivos_sem_frontmatter() {
    let v = demo();
    assert_eq!(v.notes.len(), 6);
    assert!(v.issues.is_empty(), "{:?}", v.issues);
    assert_eq!(v.skipped.len(), 1);
    assert!(v.skipped[0].ends_with("index.md"));
}

#[test]
fn monta_o_grafo_com_links_do_corpo_e_do_frontmatter() {
    let g = demo().graph();
    assert_eq!(g.edges.len(), 7);
    assert_eq!(g.edges.iter().filter(|e| e.rel == RelType::DependsOn).count(), 2);
    assert!(g.edges.iter().any(|e| e.rel == RelType::DerivedFrom), "link declarado no frontmatter");
    assert_eq!(g.unresolved.len(), 1);
}

#[test]
fn lint_encontra_o_que_o_exemplo_planta() {
    let d = demo().lint();
    let count = |code: &str| d.iter().filter(|x| x.code == code).count();
    assert_eq!(count("broken-link"), 1);
    assert_eq!(count("contradiction"), 1);
    assert_eq!(count("superseded-still-active"), 1);
    assert_eq!(count("orphan"), 1);
    assert!(d.iter().all(|x| x.severity != Severity::Error), "o exemplo não pode ter erros");
}

#[test]
fn todas_as_notas_sobrevivem_a_ida_e_volta() {
    for n in &demo().notes {
        let again = wikora_core::Note::parse(&n.note.render().unwrap()).unwrap();
        assert_eq!(again, n.note, "{}", n.path.display());
    }
}
