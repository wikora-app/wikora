# Conexão de agentes (MCP e API) — v0.1

Como um agente de IA (Claude, GPT ou um script) se conecta a um cofre do Wikora. Este documento descreve o que o `wikora-server` implementa hoje.

## 1. Credenciais

| Item | Formato | Observação |
|---|---|---|
| ID do agente | `agt_<ULID>` | público; aparece na auditoria |
| Chave de API | `wk_live_<43 caracteres base64url>` | 256 bits aleatórios do sistema; **mostrada uma única vez** |

O cofre guarda só o hash (`sha256:<hex>`) e o começo da chave (`wk_live_ab12…`) em `.wikora/agents.json` (permissão `0600` no Linux e no Mac):

```json
{
  "agents": [
    {
      "id": "agt_01M9N4FXGAHGFBDXQ5N2R6S5QJ",
      "name": "claude",
      "created": "2026-12-12T12:40:00Z",
      "key_hash": "sha256:…",
      "key_hint": "wk_live_ab12…",
      "scopes": ["read", "propose"],
      "paths": ["notes/projetos"],
      "revoked": false,
      "last_used": "2026-12-12T12:45:00Z"
    }
  ]
}
```

- **Permissões (`scopes`)**: `read` (buscar, ler, ver links) e `propose` (propor criar ou editar notas).
- **Pastas (`paths`)**: se houver, o agente só vê e só propõe dentro delas; vazio = cofre inteiro.
- A comparação da chave leva o mesmo tempo com qualquer valor. Revogar invalida a chave na hora. O último uso é registrado no máximo uma vez por minuto.

## 2. MCP

Mensagens JSON-RPC 2.0. Versões aceitas: `2025-11-25`, `2025-06-18`, `2025-03-26` e `2024-11-05` (se o cliente pedir outra, o servidor responde com a mais nova). Métodos: `initialize`, `ping`, `tools/list`, `tools/call` e notificações.

| Ferramenta | Permissão | O que faz |
|---|---|---|
| `search` | read | busca por texto (`query`, `limit`) |
| `read_note` | read | arquivo completo da nota (`note`: título ou ID) |
| `list_links` | read | links tipados que saem e que chegam |
| `list_backlinks` | read | só os links que chegam |
| `propose_write` | propose | propõe nota nova (`title`, `body`, `type`, `tags`, `summary`) |
| `propose_edit` | propose | propõe trocar o corpo de uma nota (`note`, `body`, `summary`) |
| `vault_status` | read | contagens e propostas pendentes |

Erros da ferramenta (nota inexistente, sem permissão) voltam no resultado com `isError: true`. Ferramenta desconhecida ou argumento obrigatório ausente voltam como erro JSON-RPC `-32602`.

**Nenhuma ferramenta grava no cofre.** As de escrita criam propostas (ver [propostas e auditoria](propostas-e-auditoria.md)).

### Pelo terminal (stdio)

```bash
WIKORA_AGENT_ID=agt_… WIKORA_API_KEY=wk_live_… wikora mcp --vault /caminho/do/cofre
```

Uma mensagem JSON por linha na entrada e na saída padrão; avisos vão para a saída de erro.

### Por HTTP

`POST /v1/mcp` com a mensagem no corpo. Pedidos recebem `200` com a resposta em JSON; notificações recebem `202` sem corpo. `GET /v1/mcp` responde `405` (não há fluxo de eventos do servidor).

## 3. API HTTP (`wikora serve`)

| Rota | Autenticação | O que faz |
|---|---|---|
| `GET /v1/health` | não | servidor no ar |
| `GET /v1/whoami` | sim | agente, permissões e pastas |
| `POST /v1/mcp` | sim | MCP |
| `GET /v1/search?q=…&limit=…` | sim (read) | busca |
| `GET /v1/notes/<título ou ID>` | sim (read) | lê uma nota |

Autenticação por cabeçalhos (a chave **nunca** vai na URL):

```
Authorization: Bearer wk_live_…
X-Agent-Id: agt_…
```

Respostas de erro: `401` credenciais inválidas ou revogadas, `403` sem permissão ou origem não local, `404` não encontrado, `405` método errado, `413` corpo acima de 1 MB.

## 4. Segurança

- Por padrão o servidor ouve só em `127.0.0.1` (este computador). Para outro endereço é preciso `--allow-remote`, e o recomendado é colocar **HTTPS** na frente com um túnel (Cloudflare Tunnel, Tailscale) ou proxy reverso. O servidor em si ainda não fala TLS.
- Pedidos com cabeçalho `Origin` de sites que não sejam locais são recusados (proteção contra páginas da web tentando falar com o servidor local).
- Toda chamada de agente, aceita, negada ou com erro, vai para `.wikora/audit.jsonl` com o agente, a ação e o resultado. Credenciais inválidas também são registradas.

**Ainda não implementado:** TLS próprio, limite de pedidos por agente, validade e rotação automática de chaves, OAuth para equipes e eventos ao vivo para o grafo.

## 5. Configurando um cliente

`wikora agent add <nome>` imprime a configuração pronta. Formato usado por clientes MCP (como Claude Desktop e Claude Code):

```json
{
  "mcpServers": {
    "wikora": {
      "command": "wikora",
      "args": ["mcp", "--vault", "/caminho/do/cofre"],
      "env": { "WIKORA_AGENT_ID": "agt_…", "WIKORA_API_KEY": "wk_live_…" }
    }
  }
}
```

Por HTTP, com `wikora serve` rodando:

```json
{
  "mcpServers": {
    "wikora": {
      "type": "http",
      "url": "http://127.0.0.1:8765/v1/mcp",
      "headers": { "Authorization": "Bearer wk_live_…", "X-Agent-Id": "agt_…" }
    }
  }
}
```
