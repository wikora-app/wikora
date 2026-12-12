# Wikora — Especificação v0.4

> Base de conhecimento **feita do zero para humanos e agentes de IA**. Open-core: núcleo aberto no GitHub, versão premium por assinatura.
> Status: rascunho aprovado em conversa. **Nenhum código de produto escrito ainda** (existe apenas um protótipo de interface, ver seção 13).
> Nome anterior de trabalho: OPENUltron (descartado, ver seção 2).

---

## 1. Decisões já tomadas

| Tema | Decisão |
|---|---|
| Nome | **Wikora**. No logo e na edição open source pode aparecer como **OpenKora** (com K) |
| Site | **wikora.com.br** (livre no registro.br em 11/12/2026; registro pendente) |
| Relação com outros projetos | **Projeto independente** |
| Relação com o Obsidian | **Sem compatibilidade.** Formato próprio, pensado para agentes de IA (importador opcional no futuro) |
| Plataforma inicial | Desktop (Linux, Windows, Mac); mobile depois |
| Stack | **Tauri 2 + núcleo em Rust**; interface em **React**; editor CodeMirror 6 |
| Arquitetura | Servidor local embutido (`wikorad`) com API REST + MCP; a mesma interface roda no navegador contra um servidor self-hosted |
| Modelo de negócio | **Open-core**: núcleo no GitHub + premium por assinatura (site próprio, cobrança via Stripe) |
| Licença do núcleo | **AGPL-3.0 + CLA** para contribuidores |
| Prioridade | 1) IA/agentes nativos, 2) desempenho, 3) colaboração/sync |
| MVP | Desktop: cofre, editor, links tipados, backlinks, busca, grafo e **servidor MCP com revisão de diffs** |
| Compile | **Compilador de Conhecimento (LLM Wiki)**, ver seção 8 |
| Interface | Referência visual: protótipo `wikora_workspace.html` (seção 13) |

## 2. Nome e marca

- **Wikora** = *wiki* + *ágora*: o ponto de encontro entre humanos e agentes em torno de uma wiki viva.
- **Regra:** um nome só para site, repositório, comando e marca. O **K** é estilo do logo ("WiKora" / "OpenKora"), não um segundo nome.
- **Descartados:**
  - *OPENUltron*: já existem 5 repositórios com esse nome no GitHub (um ativo, na mesma categoria), `openultron.com` está registrado e "Ultron" é personagem da Marvel (risco de marca num produto pago).
  - *Icora* e *Ikora*: `.com.br` e `.com` já registrados.
- **Disponibilidade verificada em 11/12/2026** (apenas existência do nome, **não** é consulta de marca):

| Item | Situação |
|---|---|
| `wikora.com.br` | Livre (RDAP do registro.br) |
| `wikora.dev` | Sem DNS (provavelmente livre) |
| `wikora.com`, `.app`, `.ai` | Ocupados |
| Organização `wikora` no GitHub | Indisponível (nome reservado pelo GitHub) |
| **Organização oficial no GitHub** | **`wikora-app`** (criada em 12/12/2026), repositório `wikora-app/wikora` |
| `openkora` no GitHub | Organização existente e vazia (criada em set/2026) |
| npm, PyPI, crates.io `wikora` | Livres |

- **Pendências de marca:** registrar o domínio e consultar/depositar a marca no **INPI** (e USPTO/EUIPO, se for vender fora do Brasil).

## 3. Princípios

1. **Arquivos são a verdade.** Tudo é `.md` em disco. O índice (SQLite) pode ser apagado e reconstruído a qualquer momento.
2. **Agente é cidadão de primeira classe.** Lê, escreve e tem memória, sempre com permissão explícita.
3. **Nenhuma edição de IA é invisível.** Toda alteração de agente vira uma *proposta* revisável e fica no log de auditoria.
4. **Local primeiro.** Funciona offline e com modelos locais (Ollama). Nuvem é opcional.
5. **Rápido.** Cofres de 100 mil+ notas sem travar.
6. **Segredos fora do repositório.** Nenhuma chave real, domínio pessoal ou dado de negócio entra no código público.

## 4. Estrutura do cofre

```
meu-cofre/
├── notes/                 # notas (.md), qualquer subpasta
├── raw/                   # materiais brutos: uploads, páginas web, PDFs (entrada do Compile)
├── _agents/
│   └── wikorabot/
│       ├── profile.md     # persona e instruções
│       └── memory/        # memória do agente (.md)
├── index.md               # catálogo da wiki (mantido pelo agente)
├── log.md                 # histórico cronológico do que foi compilado
└── .wikora/
    ├── config.toml        # configurações do cofre
    ├── index.db           # SQLite (FTS5 + embeddings), reconstruível
    ├── audit.jsonl        # log de auditoria append-only
    └── proposals/         # edições de agentes aguardando revisão (decididas vão para proposals/archive/)
```

## 5. Formato de nota

Arquivo Markdown com frontmatter YAML de **esquema definido**:

```markdown
---
id: 01JH8K3Q7M2X9V4T6B5N0ZRWDA     # ULID, imutável (renomear o arquivo não quebra links)
type: note                          # note | person | project | decision | source | task | memory
title: Escolha da stack do Wikora
status: active                      # draft | active | archived
created: 2026-12-11T14:00:00-03:00
updated: 2026-12-11T14:00:00-03:00
author: human:nome                  # human:<nome> | agent:<nome>
tags: [arquitetura, decisao]
links:                              # links tipados declarados (opcional; também valem os inline)
  - rel: supports
    to: 01JH8K...
ai:                                 # presente só se houve participação de IA
  generated: true
  model: claude-sonnet-5-5
  review: accepted                  # pending | accepted | rejected
sources: [raw/tauri-vs-electron.md] # de onde veio a informação
---

Corpo em Markdown normal.

Link simples: [[Outra nota]]
Link tipado:  [[depends-on::Outra nota]]
Link por ID:  [[01JH8K...|texto exibido]]
```

Regras:
- `id`, `type`, `title`, `created`, `author` são obrigatórios; o restante é opcional.
- Campos desconhecidos são preservados (extensível por plugins).
- O parser valida o esquema e relata erros sem perder o arquivo.

## 6. Links tipados

Vocabulário inicial (extensível por cofre):

| Relação | Significado |
|---|---|
| `related` | Relacionado (padrão do `[[link]]` simples) |
| `depends-on` | Depende de |
| `supports` | Reforça / evidência a favor |
| `contradicts` | Contradiz |
| `derived-from` | Derivado de uma fonte |
| `part-of` | Parte de |
| `supersedes` | Substitui uma nota antiga |
| `answers` | Responde a uma pergunta |

O agente usa o tipo para raciocinar (ex.: "liste o que contradiz esta decisão"). No grafo, cada tipo tem cor, ícone e estilo de linha próprios (a cor nunca é o único sinal).

## 7. Agentes, MCP e revisão

### 7.1 Servidor MCP embutido
Ferramentas expostas (stdio e HTTP):
Implementadas (entrega 1c): `search`, `read_note`, `list_links`, `list_backlinks`, `propose_write`, `propose_edit` e `vault_status`. Previstas: `semantic_search`, `create_task`, `read_memory` e `append_memory`. Detalhes em `spec/conexao-de-agentes.md`.

Agentes **não escrevem direto**: chamam `propose_*`, que cria uma proposta em `.wikora/proposals/`.

### 7.2 Fluxo de revisão
1. Agente propõe → vira *diff* na **caixa de revisão** (Task Center), com contador visível no menu.
2. Humano **aceita**, **rejeita** ou **edita**.
3. Aceito: aplicado ao arquivo, `ai.review: accepted`, entrada no `audit.jsonl`.
4. Política de confiança por agente e por pasta: `propose` (padrão) ou `direct` (escreve direto, com log e desfazer).

### 7.3 Permissões por agente
```toml
[agents.wikorabot]
read  = ["notes/**", "raw/**"]
write = ["notes/**"]          # sempre via proposta
mode  = "propose"
tools = ["search", "read_note", "propose_write"]
```

### 7.4 Log de auditoria
Implementado no `wikora-core`; formato completo das propostas e do log em `spec/propostas-e-auditoria.md`.

JSONL append-only: `{ts, actor, tool, target, result, proposal_id}`. Alimenta *Request logs* e *Monitoring*.

## 8. Compile (Compilador de Conhecimento / LLM Wiki)

Em vez de só guardar notas, o agente **constrói e mantém uma wiki viva** a partir do material bruto.

1. **Ingest:** fontes entram em `raw/` (PDF, artigo, transcrição, conversa) e **nunca são alteradas**.
2. **Compile:** o agente lê cada fonte e cria ou atualiza notas, extrai entidades (pessoas, projetos, conceitos) e liga tudo com links tipados. Uma fonte nova pode atualizar várias notas existentes.
3. **Rastreabilidade:** cada afirmação cita a fonte (`sources:` e `derived-from`).
4. **Revisão:** tudo passa pela caixa de diffs antes de entrar na wiki.
5. **Lint:** auditoria periódica (via Scheduled Sync) que procura contradições (`contradicts`), notas órfãs, informações desatualizadas (`supersedes`), lacunas e links quebrados.
6. **Query e devolução:** boas respostas do Chat podem virar notas novas.
7. **Arquivos-guia:** `index.md` (catálogo) e `log.md` (histórico), mantidos pelo agente.

**Agent experience:** memória e aprendizados do agente, alimentados pelas revisões (ex.: "esta usuária rejeita resumos longos"), com métricas de acerto e feedback.

**OAuth verify:** verificação de contas e integrações por OAuth (GitHub, Google, Microsoft). OAuth 2.1 é o modo de acesso de equipes no premium.

## 9. Conexão de agentes (API)

Um agente se conecta ao Wikora com **três credenciais**:

| Item | Formato | Função |
|---|---|---|
| **URL** | `http://127.0.0.1:8765/v1` (local) | Endereço do servidor (`wikora serve`). Por padrão só aceita conexões deste computador; para acesso remoto, `--allow-remote` com **HTTPS** na frente (túnel ou proxy). TLS próprio ainda não implementado |
| **ID do agente** | `agt_<ULID>` | Identifica o agente e liga às permissões dele no `config.toml` |
| **API Key** | `wk_live_<32 bytes em base64url>` (ou `wk_test_`) | Segredo, **exibido uma única vez**; o servidor guarda só o hash |

Autenticação:
```
POST https://seu-servidor/v1/mcp
Authorization: Bearer wk_live_...
X-Agent-Id: agt_...
```
- A chave **nunca vai na URL** (query string).
- Chave presa ao ID: só vale para o agente que a criou.
- Prefixo (`wk_live_`/`wk_test_`) permite detecção por scanners de segredo.

Endpoints (implementados): `GET /v1/health`, `GET /v1/whoami` (valida a conexão e devolve agente e permissões), `POST /v1/mcp` (MCP por HTTP), `GET /v1/search` e `GET /v1/notes/<título ou ID>`. Previsto: `/v1/proposals`.

Segurança (implementado): hash SHA-256 comparado em tempo constante; escopos `read` e `propose`; pastas liberadas por agente; revogação imediata; recusa de `Origin` não local; limite de 1 MB por pedido; toda requisição (aceita, negada ou com erro) vai para o `audit.jsonl`. Previsto: validade e rotação de chaves, limite de requisições por agente, lista de IPs. Chaves de provedores de modelo ficarão no chaveiro do sistema operacional.

Interface (Connection Settings): botão **Conectar agente** (gera ID e chave e mostra a chave uma vez), URL com trechos de configuração para Claude Code, Claude Desktop e outros clientes MCP, **Testar conexão**, lista de agentes (último uso, escopos) e **Revogar**.

Acesso externo em modo self-hosted: túnel seguro (Cloudflare Tunnel ou Tailscale), sem abrir porta no roteador.

## 10. Mapa de janelas

Barra lateral com 4 seções; área central com **abas e painéis divididos**; **paleta de comandos** (`Ctrl+K`).

### WORKSPACE
| Janela | Função |
|---|---|
| Home | Painel: notas recentes, atividade dos agentes, contador de revisões pendentes |
| Filesystem | Árvore do cofre + editor + backlinks; **Grafo** como modo/aba |
| WikoraBot | Agente nativo: persona, modelo, memória, permissões, ferramentas |
| Retrieval | Busca híbrida (BM25 + vetorial com fusão RRF); gerência do índice e das fontes |
| Skills | Biblioteca de habilidades/ferramentas dos agentes (inclui MCP) |
| Compile | Compilador de Conhecimento (seção 8) |
| Uploads | Importar PDF, imagem, áudio, web → OCR/transcrição → `raw/` |
| Chat | Conversa com cofre e agentes, citando as notas usadas |

### ACTIVITY
| Janela | Função |
|---|---|
| Sessions | Histórico de sessões dos agentes, retomáveis |
| Agent experience | Memória, aprendizados, feedback e métricas dos agentes |
| Request logs | Visualização do `audit.jsonl` |
| Task Center | Fila de tarefas + **caixa de revisão de diffs** |
| Scheduled Sync | Agendamentos: sync de fontes, reindexação, lint, agentes recorrentes |
| Monitoring | Índice, tokens/custo, erros, latência |

### SETTINGS
| Janela | Função |
|---|---|
| Connection Settings | Conexão de agentes (seção 9), provedores de modelo (Ollama, Anthropic, OpenAI), servidores MCP |
| Users & Permissions | Usuários e permissões por agente; equipes = premium |
| OAuth Verify | Verificação de contas/integrações por OAuth |

### RESOURCES
Documentation · About · SDK & API

## 11. Arquitetura técnica

```
┌─────────────────────────────┐   ┌──────────────────────┐
│  Interface (Tauri) / Web    │   │  Agentes externos    │
│  React + CodeMirror         │   │  (Claude, GPT, ...)  │
└──────────────┬──────────────┘   └──────────┬───────────┘
               │ REST / WebSocket             │ MCP (stdio/HTTP)
        ┌──────▼──────────────────────────────▼───────┐
        │  wikorad  (servidor local, Rust)            │
        │  parser · links · busca · propostas · auth  │
        │  scheduler · auditoria · plugins            │
        └──────┬──────────────────────┬───────────────┘
        ┌──────▼──────┐        ┌──────▼───────────────┐
        │ Cofre (.md) │        │ index.db (SQLite +   │
        │  no disco   │        │ FTS5 + sqlite-vec)   │
        └─────────────┘        └──────────────────────┘
```

- **Índice:** tabelas `notes`, `links(rel)`, `chunks`, `embeddings`, `fts`. Reconstruível.
- **Sync (Fase 2+):** CRDT (Yjs ou Automerge). P2P/self-hosted grátis; nuvem gerenciada premium.
- **Plugins:** API estável e versionada, com permissões declaradas.

## 12. Repositório e linha de comando

### 12.1 Repositório (monorepo público; premium em repositório privado separado)
```
wikora/
├── crates/
│   ├── wikora-core/      # parser de notas, esquema, links tipados
│   ├── wikora-index/     # SQLite + busca + embeddings
│   ├── wikora-server/    # daemon `wikorad` (REST + MCP)
│   ├── wikora-compile/   # pipeline do Compilador de Conhecimento
│   └── wikora-cli/       # o comando `wikora`
├── apps/
│   ├── desktop/          # Tauri 2
│   └── web/              # interface React (a mesma do desktop)
├── sdk/                  # SDKs (TypeScript, Python)
├── plugins/              # plugins de exemplo
├── spec/                 # formato da nota, ferramentas MCP, OpenAPI
├── examples/cofre-demo/  # cofre de exemplo
├── docs/
├── .github/              # CI, modelos de issue/PR
└── LICENSE (AGPL-3.0) · CLA.md · CONTRIBUTING.md · SECURITY.md · README.md
```
Contribuição: `git clone`, `just dev`. Releases por GitHub Actions, binários assinados para Linux, Windows e Mac, com checksum.

### 12.2 Comandos
Instalação: script instalador, Homebrew, winget/scoop, `.deb`/AppImage ou `cargo install`.

```
wikora init ~/meu-cofre         # cria o cofre (notes/, raw/, .wikora/)
wikora                          # numa pasta de cofre: sobe o servidor local e abre o app
wikora serve                    # servidor HTTP local (API + MCP em /v1/mcp)
wikora agent add claude         # gera ID + API Key (mostra uma vez) e o trecho de config MCP
wikora mcp                      # modo stdio para clientes MCP
wikora compile raw/artigo.pdf   # roda o Compile e gera propostas
wikora review                   # revisão de diffs no terminal
wikora search "texto"
wikora lint                     # contradições, órfãs, links quebrados
wikora doctor                   # diagnóstico da instalação
wikora login                    # premium: liga sync e IA hospedada
```
Alias curto: `wk`.

O comando `wikora` sem argumentos: detecta o cofre (`.wikora/`), sobe o `wikorad` se necessário (um servidor por usuário, vários cofres) e abre a interface: **app desktop** (padrão recomendado); sem tela (SSH), TUI ou URL local com token.

### 12.3 Arquivos no computador do usuário
- `~/.config/wikora/`: configuração global e lista de cofres.
- Chaveiro do sistema: chaves de API e tokens (nunca em texto puro).
- `~/.local/share/wikora/`: logs e cache de modelos locais.
- Em cada cofre: os `.md` e `.wikora/`.

## 13. Interface

### 13.1 Protótipo de referência
`wikora_workspace.html`: protótipo em arquivo único (HTML, Tailwind e Lucide via CDN, JavaScript puro), gerado em outra ferramenta e renomeado para Wikora.
- Implementa as **20 janelas** da seção 10, com **dados de exemplo neutros** (7 notas sobre o próprio Wikora, skills, tarefas, logs, agendamentos).
- Tudo é **simulado** e salvo no `localStorage`; não faz chamadas de rede. Os números de Monitoring e Agent experience são fictícios.
- É **referência de layout e fluxos**, não o produto: a interface real será em React sobre o `wikorad`.

### 13.2 Identidade visual (a validar)
Base do protótipo: tema escuro, fundo `#0a0c12`, painéis `#131824`, bordas `#222b3e`, destaque violeta `#7c5cff` e ciano `#38bdf8`. Foram avaliadas também as direções sóbrias *Grafite* (índigo), *Petróleo* (turquesa) e *Papel* (claro, azul-cobalto); a escolha final fica em aberto.

Regras de significado das cores (valem em qualquer paleta):
- **Humano = neutro; agente de IA = cor própria** (ciano na paleta atual).
- **Revisão pendente** = cor própria, com contador no menu.
- **Aceito/adicionado** = verde; **rejeitado/removido/contradição** = vermelho.
- Cada tipo de link tem cor, ícone e estilo de linha (nunca só cor); o diff usa `+`/`−`.
- Tema escuro por padrão e tema claro opcional, da mesma família de cor.

Pendências de design: medir contraste (WCAG AA), definir logo (o K do nome) e tipografia (sans na interface, mono em código e frontmatter).

### 13.3 Grafo interativo e ao vivo

Página própria (**Grafo**, em WORKSPACE) e versões compactas no Filesystem, na janela flutuante e na Home. Protótipo já implementado em `wikora_workspace.html`.

- **Links tipados** (seção 6) com cor, estilo de linha (contínua, tracejada, pontilhada) e seta própria; filtro por tipo.
- **Personalização:** tema do grafo (Wikora, Grafite, Petróleo, Papel), cor dos nós por pasta, tag, autor (humano/IA) ou conexões, tamanho por conexões ou texto, rótulos, linhas curvas ou retas, opacidade e escalas. Visuais podem ser **salvos com nome**, aplicados e apagados.
- **Layouts:** física (padrão), radial, hierárquico, por pasta e círculo. Parâmetros de física ajustáveis (repulsão, comprimento dos links, gravidade).
- **Interação:** arrastar, zoom e pan, fixar nós, busca com destaque, escopo global ou local (1 a 3 saltos), filtros (pasta, tag, tipo de relação, ocultar órfãs), menu de contexto, **modo "Ligar nós"** para criar um link tipado arrastando de um nó a outro, exportação em PNG e JSON.
- **Geradores de modelo:** Projeto, Decisão (ADR), Mapa de estudo, Reunião e Produto geram um hub com notas e links tipados; "Hub das visíveis" cria um mapa de conteúdo. Podem entrar como **propostas** (revisão) ou direto.
- **Ao vivo com o agente:** eventos `visit`, `traverse`, `propose`, `flag` e `accepted` animam o grafo em tempo real (nós lidos acendem em ciano, partículas percorrem os links seguidos, nós propostos aparecem tracejados e pendentes, contradições pulsam em vermelho). O painel mostra a atividade, as propostas (aceitar/rejeitar uma a uma ou todas) e controles de missão (iniciar, pausar, parar, velocidade, seguir o agente).
- **Missões simuladas no protótipo:** responder pergunta (busca híbrida real nas notas), explorar a wiki, compilar upload, auditar (lint: contradições, órfãs, links quebrados) e expandir nota.
- **No produto:** os mesmos eventos chegam por WebSocket/MCP do `wikorad`; cada requisição do agente (`read_note`, `propose_write`…) vira um evento do grafo.

## 14. Gratuito x premium

| Gratuito (GitHub, AGPL) | Premium (assinatura) |
|---|---|
| Editor, links tipados, grafo, busca | Sync em nuvem gerenciado |
| Servidor MCP + revisão de diffs | IA hospedada (modelos de ponta, cota inclusa) |
| Agentes locais (Ollama), busca semântica local | Colaboração em tempo real / equipes |
| Sync P2P / self-hosted, plugins e temas | Apps mobile, publicação web de notas |
| Uploads, Compile, Scheduled Sync locais | Scheduled Sync na nuvem, backup e histórico estendido, suporte |

### 14.1 Cobrança (Stripe)
- **Stripe Checkout** e **Customer Portal** (troca de plano, cartão e cancelamento pelo próprio cliente).
- **Webhooks** ligam o pagamento à conta; o app só consulta o plano ativo (`wikora login`).
- Todo o código de cobrança e contas fica no **repositório privado do premium**; o repositório público não tem chaves nem lógica de cobrança.
- Pix e boleto só funcionam se a conta Stripe for brasileira.
- Rascunho de planos (valores a definir): **Wikora** (grátis), **Pro** (individual), **Team** (por usuário).
- Estado atual: apenas uma conta Stripe de teste conectada; nada criado nela.

## 15. Roadmap

| Fase | Entrega |
|---|---|
| **0 — Fundação** | Esta spec fechada, marca/domínio/organização registrados, licença, repositório, CI |
| **1 — MVP desktop** | `wikora-core` (parser + links tipados), índice + busca, editor, backlinks, grafo, **MCP + caixa de revisão**, auditoria. Entregas: (a) índice SQLite e comando `wikora` no terminal (**feito**); (b) propostas e auditoria, com `wikora propose`, `wikora review` e `wikora audit` (**feito**, formato em `spec/propostas-e-auditoria.md`); (c) servidor com MCP (terminal e HTTP local) e chaves de API: `wikora agent`, `wikora mcp` e `wikora serve` (**feito**, detalhes em `spec/conexao-de-agentes.md`); (d) aplicativo desktop (Tauri + React): primeira versão com cofre, árvore de notas, editor com visualização, busca e links (**feito**); a seguir caixa de revisão, grafo e empacotamento |
| **2 — Agentes** | Chat, WikoraBot (Ollama), busca semântica, Uploads, Compile, Skills, Task Center completo, plugins, sync P2P |
| **3 — Premium** | Site, contas, assinaturas (Stripe), sync em nuvem, IA hospedada, Users & Permissions de equipe |
| **4 — Expansão** | Mobile, colaboração em tempo real, publicação web, importador do Obsidian (opcional) |

## 16. Pontos em aberto

**Ações do dono do projeto**
1. Registrar `wikora.com.br` (e `wikora.dev`).
2. ~~Criar a organização no GitHub~~ (feito: `wikora-app`).
3. Consultar e depositar a marca no INPI.
4. Ter uma conta Stripe de produção.

**Decisões**
1. Confirmar o uso de OpenKora: só estilo do logo e da edição open source, com Wikora como nome oficial.
2. Comportamento padrão de `wikora` no terminal: app desktop (recomendado), TUI ou navegador.
3. Repositório premium privado e separado (recomendado).
4. Planos, preços, moeda e periodicidade.
5. Nome do agente nativo (provisório: WikoraBot).
6. Paleta final e logo.

**Planejamento ainda não feito**
- Contrato exato das ferramentas MCP (entradas e saídas).
- Pipeline do Compile em detalhe (prompts, custo em tokens).
- Desenho das telas em React e da tela de revisão de diffs.
