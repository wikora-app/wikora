# Formato de nota do Wikora — v0.1

Este documento descreve o que o `wikora-core` aceita hoje. Ele é normativo: se o código e este texto divergirem, um dos dois tem um bug.

## 1. Arquivo

- Uma nota é um arquivo `.md` em UTF-8.
- O arquivo começa com uma linha `---`, seguida do frontmatter YAML, seguida de outra linha `---`. O resto é o corpo, em Markdown.
- Aceita `LF` ou `CRLF` e um BOM inicial opcional.
- Arquivos `.md` **sem** frontmatter (ex.: `index.md`, `log.md`) não são notas: são ignorados pelo cofre.

## 2. Frontmatter

| Campo | Obrigatório | Formato | Observação |
|---|---|---|---|
| `id` | sim | ULID (26 caracteres, Crockford Base32) | Imutável. Normalizado para maiúsculas |
| `type` | sim | `note`, `person`, `project`, `decision`, `source`, `task`, `memory` | |
| `title` | sim | texto não vazio | Usado para resolver `[[Título]]` |
| `status` | não | `draft`, `active`, `archived` | Padrão: `active` |
| `created` | sim | RFC 3339 (`2026-12-11T14:00:00-03:00` ou `...Z`) | |
| `updated` | não | RFC 3339 | |
| `author` | sim | `human:<nome>` ou `agent:<nome>` | |
| `tags` | não | lista de textos | |
| `links` | não | lista de `{ rel, to, note? }` | `to` é um ID ou um título. `rel` padrão: `related` |
| `ai` | não | `{ generated, model?, review? }` | `review`: `pending`, `accepted`, `rejected` |
| `sources` | não | lista de caminhos ou URLs | De onde veio a informação |
| outros | não | qualquer YAML | **Preservados** na leitura e na gravação |

Valores fora desses formatos tornam a nota inválida (o cofre registra o erro e segue lendo as outras).

## 3. Links no corpo

| Sintaxe | Significado |
|---|---|
| `[[Título]]` | link `related` para a nota com esse título |
| `[[depends-on::Título]]` | link tipado |
| `[[01JH8K3Q7M2X9V4T6B5N0ZRWDA]]` | link por ID |
| `[[supports::01JH8K...\|texto]]` | link tipado por ID, com texto exibido |

Relações conhecidas: `related`, `depends-on`, `supports`, `contradicts`, `derived-from`, `part-of`, `supersedes`, `answers`.

Regras:
- Links dentro de **código** (blocos ``` ou ~~~ e trechos em crase) são ignorados.
- Um link não atravessa linhas. `[[` sem `]]` na mesma linha é texto comum.
- Prefixo desconhecido (`[[foo::Algo]]`) vira link `related` para o título `foo::Algo` e gera um aviso `unknown-relation`.
- Links declarados em `links:` no frontmatter valem tanto quanto os do corpo.

## 4. Resolução

- Por ID: exato.
- Por título: **sem diferenciar maiúsculas e minúsculas**.
- Se dois ou mais títulos forem iguais, o link é **ambíguo** e não é resolvido.
- Links de uma nota para ela mesma são ignorados.
- Arestas repetidas (mesma origem, destino e relação) contam uma vez.

## 5. Cofre

- O cofre é uma pasta lida recursivamente.
- São ignorados: pastas ocultas (`.wikora`, `.git`…), `raw/` (material bruto), `target/`, `node_modules/` e links simbólicos.

## 6. Lint (saúde do cofre)

| Código | Gravidade | Quando |
|---|---|---|
| `invalid-note` | erro | frontmatter inválido |
| `duplicate-id` | erro | o mesmo ID em mais de uma nota |
| `duplicate-title` | aviso | o mesmo título em mais de uma nota |
| `broken-link` | aviso | link para título ou ID inexistente |
| `ambiguous-link` | aviso | link para título repetido |
| `unknown-relation` | aviso | prefixo de relação desconhecido |
| `orphan` | info | nota ativa sem links de entrada nem de saída |
| `contradiction` | info | existe um link `contradicts` (vale revisar) |
| `superseded-still-active` | info | uma nota substitui outra que ainda está ativa |

## 7. Exemplo

```markdown
---
id: 01JH8K3Q7M2X9V4T6B5N0ZRWDA
type: decision
title: Escolha da stack
created: 2026-12-11T14:00:00-03:00
author: human:ana
tags: [arquitetura]
links:
  - rel: supports
    to: 01JH8K3Q7M2X9V4T6B5N0ZRWDB
---

Usaremos Tauri 2 com [[depends-on::Núcleo em Rust]].
```
