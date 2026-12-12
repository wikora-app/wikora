# Protótipo de interface

`wikora_workspace.html` é um protótipo em arquivo único (HTML, Tailwind, Lucide e Chart.js via CDN, JavaScript puro). Abra no navegador com internet.

- Implementa as 21 telas do produto (incluindo o **Grafo** interativo e ao vivo).
- Os dados são de exemplo e ficam no `localStorage` do navegador. Nada é enviado pela rede.
- O agente é **simulado**. No produto, os mesmos eventos virão do servidor `wikorad` via MCP/WebSocket.
- É referência de layout e fluxos. A interface real será em React (`apps/web`) sobre o servidor local.
