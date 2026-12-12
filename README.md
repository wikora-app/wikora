# Wikora

> Base de conhecimento feita do zero para **humanos e agentes de IA**.
> Arquivos Markdown abertos, links tipados, grafo ao vivo e agentes que propõem edições para você revisar.

**Status:** Fase 1 em andamento. Já dá para usar o Wikora **no terminal** (`wikora`) e conectar agentes de IA por MCP. O **aplicativo desktop** tem a primeira versão: abrir cofres, árvore de notas, editor com visualização, busca e links tipados.

## O que é

- **Seus arquivos, sempre.** Cada nota é um `.md` com frontmatter. O índice pode ser apagado e reconstruído.
- **Links tipados.** Além de `[[Outra nota]]`, você escreve `[[depends-on::Outra nota]]`, `[[contradicts::...]]`, `[[supersedes::...]]` e outros. Agentes usam o tipo para raciocinar.
- **Agentes de primeira classe.** Agentes se conectam por MCP, **propõem** edições e você aceita ou rejeita cada diff. Tudo fica num log de auditoria.
- **Compilador de Conhecimento.** O agente transforma material bruto (`raw/`) em notas ligadas, citando as fontes.
- **Local primeiro.** Funciona offline e com modelos locais. A nuvem é opcional.

A especificação completa está em [`docs/SPEC.md`](docs/SPEC.md). O formato de nota está em [`spec/formato-de-nota.md`](spec/formato-de-nota.md), e as propostas e a auditoria em [`spec/propostas-e-auditoria.md`](spec/propostas-e-auditoria.md).

## Estrutura do repositório

```
crates/wikora-core/   núcleo: formato de nota, links tipados, grafo e lint
crates/wikora-index/  índice SQLite: busca de texto (FTS5), links e backlinks
crates/wikora-server/ conexão de agentes: chaves de API, MCP e API HTTP local
apps/desktop/         aplicativo desktop (Tauri 2 + React)
crates/wikora-cli/    o comando `wikora`
docs/SPEC.md          especificação do produto
spec/                 especificações técnicas (formato de nota)
examples/cofre-demo/  cofre de exemplo usado nos testes
prototype/            protótipo de interface em HTML (referência visual)
```

As próximas pastas (`apps/web`…) entram nas próximas entregas, conforme o roadmap da SPEC.

## Usar no terminal

Instale a partir do código (requer Rust 1.85 ou mais novo):

```bash
cargo install --path crates/wikora-cli
```

Crie um cofre e comece a escrever:

```bash
wikora init meu-cofre
```

```bash
cd meu-cofre && wikora new "Escolha da stack" --type decision --tags arquitetura
```

| Comando | O que faz |
|---|---|
| `wikora init [PASTA]` | Cria um cofre (`notes/`, `raw/`, `.wikora/`) com duas notas de boas-vindas |
| `wikora new "Título"` | Cria uma nota (`--type`, `--tags`, `--author`, `--dir`) |
| `wikora search termos` | Busca em títulos, tags e texto, sem diferenciar acentos e aceitando começo de palavra |
| `wikora links "Título"` | Mostra os links tipados que saem e que chegam na nota |
| `wikora lint` | Aponta links quebrados, títulos repetidos, notas órfãs, contradições e mais |
| `wikora reindex` | Reconstrói o índice de busca (normalmente é automático) |
| `wikora status` | Resumo do cofre |
| `wikora propose new` / `propose edit` | Propõe criar ou editar uma nota, como um agente faria; nada é gravado até alguém aceitar |
| `wikora review` | Lista as propostas; `review show` mostra o diff, `review accept` aplica e `review reject` descarta |
| `wikora audit` | Log de auditoria: quem criou, propôs, aceitou ou rejeitou o quê |
| `wikora agent add <nome>` | Cria um agente de IA com chave de API (mostrada uma vez) e imprime a configuração para conectar; também `agent list` e `agent revoke` |
| `wikora mcp` | Servidor MCP pelo terminal, para clientes como o Claude |
| `wikora serve` | Servidor HTTP local (API e MCP em `/v1/mcp`), só para este computador por padrão |

Os comandos acham o cofre subindo a partir da pasta atual; para outro lugar, use `--vault PASTA`. O índice fica em `.wikora/index.db`, é atualizado sozinho quando os arquivos mudam e pode ser apagado sem perda de dados.

## Aplicativo desktop

Primeira versão em `apps/desktop` (Tauri 2 + React): abre ou cria um cofre, mostra a árvore de notas, edita com visualização ao lado (salva sozinho), busca com `Ctrl+K` e mostra os links tipados que saem e chegam em cada nota.

No Linux, o Tauri precisa de algumas bibliotecas do sistema (em Debian/Ubuntu):

```bash
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev
```

Para rodar em modo de desenvolvimento (precisa de Node 20 ou mais novo):

```bash
cd apps/desktop && npm install && npm run tauri dev
```

Só a interface, no navegador, com um cofre de demonstração em memória:

```bash
cd apps/desktop && npm run dev
```

## Conectar um agente de IA

1. Crie o agente e guarde a chave (ela aparece só uma vez):

```bash
wikora agent add claude
```

2. Cole no seu cliente MCP a configuração que o comando imprime. Pelo terminal, o cliente roda `wikora mcp` com `WIKORA_AGENT_ID` e `WIKORA_API_KEY`; por HTTP, rode `wikora serve` e use `http://127.0.0.1:8765/v1/mcp` com os cabeçalhos `Authorization: Bearer …` e `X-Agent-Id: …`.

3. O agente busca, lê e segue links; quando quiser escrever, cria uma **proposta** que você revisa com `wikora review`. Tudo fica em `wikora audit`.

Detalhes e formato em [`spec/conexao-de-agentes.md`](spec/conexao-de-agentes.md).

## Para desenvolver

Requer Rust 1.85 ou mais novo.

```bash
cargo test
```

```bash
cargo clippy --all-targets -- -D warnings
```

```bash
cargo fmt --all
```

Exemplo de uso do núcleo:

```rust
use wikora_core::Vault;

let cofre = Vault::open("examples/cofre-demo")?;
for d in cofre.lint() {
    println!("{:?} {} {}", d.severity, d.code, d.message);
}
```

Para ver o protótipo de interface, abra `prototype/wikora_workspace.html` no navegador (precisa de internet para carregar Tailwind, Lucide e Chart.js).

## Licença

O núcleo é distribuído sob a **GNU AGPL-3.0** (veja [`LICENSE`](LICENSE)). Contribuições exigem aceitar o [CLA](CLA.md), o que permite manter a edição premium separada.

## Contribuindo e segurança

- Como contribuir: [`CONTRIBUTING.md`](CONTRIBUTING.md)
- Código de conduta: [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md)
- Relatar falhas de segurança: [`SECURITY.md`](SECURITY.md)
