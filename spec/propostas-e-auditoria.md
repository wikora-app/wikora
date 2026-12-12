# Propostas de edição e auditoria — v0.1

Agentes não gravam direto no cofre. Eles **propõem** uma mudança, um humano revisa o diff e aceita ou rejeita, e cada passo fica no log de auditoria. Este documento descreve o que o `wikora-core` implementa hoje.

## 1. Onde fica cada coisa

```
.wikora/
├── proposals/
│   ├── <id>.json          # propostas pendentes
│   └── archive/<id>.json  # propostas decididas (aceitas ou rejeitadas)
└── audit.jsonl            # log de auditoria, uma linha JSON por ação
```

Diferente do índice (`index.db`), propostas e auditoria **não** são reconstruíveis: são o histórico de decisões. Vale versioná-las junto com as notas.

## 2. Proposta

```json
{
  "id": "01M9N3TM2K05PN1AA70T6QBKTD",
  "status": "pending",
  "created": "2026-12-12T12:32:12Z",
  "actor": "agent:wikorabot",
  "summary": "explica melhor as relações",
  "change": {
    "kind": "update",
    "note_id": "01JH8K3Q7M2X9V4T6B5N0ZRWDA",
    "path": "notes/links-tipados.md",
    "base_hash": "fnv1a64:3f2a…",
    "content": "---\nid: …\n---\n\n# Links tipados\n…"
  },
  "decision": { "by": "human:ana", "at": "2026-12-12T12:40:00Z", "reason": "…" }
}
```

| Campo | Significado |
|---|---|
| `id` | ULID da proposta. Os comandos aceitam o começo dele (mínimo 4 caracteres, sem ambiguidade) |
| `status` | `pending`, `accepted` ou `rejected` |
| `actor` | quem propôs: `agent:<nome>` ou `human:<nome>` |
| `summary` | por que a mudança foi proposta (opcional) |
| `change.kind` | `create` (nota nova em `path`) ou `update` (substitui a nota `note_id`) |
| `change.content` | o arquivo completo proposto (frontmatter + corpo) |
| `change.base_hash` | só em `update`: impressão digital da versão da nota sobre a qual a proposta foi feita |
| `decision` | presente depois da decisão; `reason` é opcional (motivo da rejeição) |

## 3. Regras

**Ao propor**
- O conteúdo precisa ser uma nota válida (ver [formato de nota](formato-de-nota.md)).
- `create`: o caminho é relativo, termina em `.md`, fica fora de pastas ocultas e de `raw/`, e ainda não existe (nem em outra proposta pendente). ID e título não podem repetir os de notas existentes.
- `update`: o conteúdo mantém o mesmo `id` da nota e precisa mudar alguma coisa.
- Se quem propõe é um **agente**, o frontmatter ganha `ai.generated: true` e `ai.review: pending`. Só essas linhas são tocadas, para o diff mostrar apenas o que mudou.

**Ao aceitar**
- `create` falha se o arquivo passou a existir.
- `update` falha com **conflito** se a nota mudou depois da proposta (o `base_hash` não bate). Dá para revisar de novo ou forçar (`--force`). Se a nota foi movida, ela é encontrada pelo ID.
- Propostas de agentes passam a ter `ai.review: accepted`.
- O arquivo é gravado de forma atômica (arquivo temporário + renomear) e a proposta vai para `archive/`.

**Ao rejeitar**
- Nada muda no cofre. A proposta vai para `archive/` com o motivo, se houver.

## 4. Log de auditoria

Cada linha de `audit.jsonl` é um objeto JSON:

```json
{"ts":"2026-12-12T12:32:12Z","actor":"agent:wikorabot","action":"propose","target":"notes/links-tipados.md","result":"pending","proposal_id":"01M9N3TM2K05PN1AA70T6QBKTD"}
```

| Ação | Resultado | Quando |
|---|---|---|
| `create` | `ok` | nota criada diretamente por um humano (`wikora new`) |
| `propose` | `pending` | proposta registrada |
| `accept` | `applied` | proposta aceita e aplicada |
| `accept` | `conflict` | tentativa de aceitar que esbarrou em conflito (`detail` explica) |
| `reject` | `rejected` | proposta rejeitada (`detail` traz o motivo) |

O log só cresce: linhas antigas nunca são reescritas. Linhas ilegíveis são ignoradas na leitura.

## 5. No terminal

```bash
wikora propose new "Título" --as agent:bot --body "Texto" --summary "por quê"
```

```bash
wikora propose edit "Título" --body-file novo-corpo.md --as agent:bot
```

```bash
wikora review
```

```bash
wikora review show 01M9N3TM2K05
```

```bash
wikora review accept 01M9N3TM2K05
```

```bash
wikora review reject 01M9N3TM2K05 --reason "prefiro o texto atual"
```

```bash
wikora audit --limit 20
```

`propose edit` troca só o corpo e mantém o frontmatter. Sem `--as`, quem propõe é `WIKORA_AGENT` ou `agent:cli`; quem decide é `WIKORA_AUTHOR` ou o usuário do sistema.
