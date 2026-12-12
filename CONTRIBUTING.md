# Como contribuir

Obrigado pelo interesse no Wikora!

## Antes de começar

1. Leia a [especificação](docs/SPEC.md) e o [formato de nota](spec/formato-de-nota.md).
2. Para mudanças grandes, abra uma *issue* antes, descrevendo o problema e a proposta.
3. Ao abrir seu primeiro *pull request*, você aceita o [CLA](CLA.md).

## Fluxo

1. Crie um branch a partir de `main` (`feat/...`, `fix/...`, `docs/...`).
2. Faça commits pequenos, com mensagem clara no imperativo.
3. Antes de abrir o PR, rode:

```bash
cargo fmt --all
```

```bash
cargo clippy --all-targets -- -D warnings
```

```bash
cargo test
```

Se mexer no aplicativo desktop, rode também `npm run build` em `apps/desktop` e `cargo clippy -p wikora-desktop --all-targets -- -D warnings`.

4. Descreva no PR o que mudou e como testou.

## Regras do projeto

- **Arquivos são a verdade.** Nada pode depender de estado que não seja reconstruível a partir dos `.md`.
- **Nenhuma edição de IA é invisível.** Escritas de agentes passam por proposta e auditoria.
- **Sem segredos no repositório.** Nunca versione chaves, tokens, senhas ou dados pessoais. Use placeholders (`wk_test_EXEMPLO`, `agt_EXEMPLO`).
- **Testes junto com o código.** Toda regra nova do formato ou do grafo precisa de teste.
