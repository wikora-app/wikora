// Cofre de demonstração em memória, usado quando a interface roda num navegador comum
// (sem o Tauri). Imita o comportamento dos comandos em Rust o suficiente para desenvolver
// e testar a interface.

import { NOT_A_VAULT } from "./api";
import type { Backend, Hit, Links, NoteFull, NoteSummary, VaultInfo } from "./api";
import { frontmatterField, parseLinkTarget, relMeta, splitFrontmatter } from "./markdown";

type Raw = { path: string; content: string };

const note = (id: string, type: string, title: string, tags: string, body: string, extra = "") =>
  `---\nid: ${id}\ntype: ${type}\ntitle: ${title}\ncreated: 2026-12-11T10:00:00-03:00\nauthor: human:demo\ntags: [${tags}]\n${extra}---\n\n${body}\n`;

const DEMO: Raw[] = [
  {
    path: "notes/arquitetura-do-wikora.md",
    content: note(
      "01JH8K3Q7M2X9V4T6B5N0ZRWDA",
      "project",
      "Arquitetura do Wikora",
      "arquitetura, rust",
      "# Arquitetura do Wikora\n\nO Wikora é um servidor local em Rust com interface em Tauri.\n\n- Depende do [[depends-on::Formato de Nota]] aberto.\n- Agentes entram por MCP: [[supports::Conexão de Agentes]].\n- Ideia futura: um sistema de [[Plugins]] (ainda sem nota).",
    ),
  },
  {
    path: "notes/formato-de-nota.md",
    content: note(
      "01JH8K3Q7M2X9V4T6B5N0ZRWDB",
      "note",
      "Formato de Nota",
      "formato",
      "# Formato de Nota\n\nCada nota tem `id`, `type`, `title` e `author`. Links tipados usam `[[relação::Título]]`.\n\nFaz parte da [[part-of::Arquitetura do Wikora]].",
    ),
  },
  {
    path: "notes/conexao-de-agentes.md",
    content: note(
      "01JH8K3Q7M2X9V4T6B5N0ZRWDC",
      "note",
      "Conexão de Agentes",
      "mcp, api",
      "# Conexão de Agentes\n\nUm agente se conecta com **URL HTTPS**, ID do agente e API Key. Escritas viram propostas.\n\nSegue o [[depends-on::Formato de Nota]].",
      "ai:\n  generated: true\n  review: accepted\n",
    ),
  },
  {
    path: "notes/modelo-open-core.md",
    content: note(
      "01JH8K3Q7M2X9V4T6B5N0ZRWDD",
      "decision",
      "Modelo Open-core",
      "negocio, licenca",
      "# Modelo Open-core\n\nNúcleo gratuito (AGPL-3.0) e premium por assinatura.\n\nEsta decisão [[supersedes::Licença permissiva (Apache-2.0)]].",
    ),
  },
  {
    path: "notes/licenca-permissiva.md",
    content: note(
      "01JH8K3Q7M2X9V4T6B5N0ZRWDE",
      "note",
      "Licença permissiva (Apache-2.0)",
      "licenca",
      "# Licença permissiva (Apache-2.0)\n\nAtrai mais adoção, mas permite clones fechados. [[contradicts::Modelo Open-core]].",
    ),
  },
  {
    path: "notes/projetos/ideias-soltas.md",
    content: note(
      "01JH8K3Q7M2X9V4T6B5N0ZRWDF",
      "note",
      "Ideias soltas",
      "rascunho",
      "# Ideias soltas\n\nExportar o grafo como imagem e temas de cores personalizados.",
    ),
  },
];

const DEMO_ROOT = "/demo/cofre-de-exemplo";

function normalize(s: string): string {
  return s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
}

function parse(r: Raw): NoteFull {
  const { frontmatter } = splitFrontmatter(r.content);
  const tagsRaw = frontmatterField(frontmatter, "tags") ?? "";
  return {
    id: frontmatterField(frontmatter, "id") ?? r.path,
    title: frontmatterField(frontmatter, "title") ?? r.path,
    path: r.path,
    folder: r.path.includes("/") ? r.path.slice(0, r.path.lastIndexOf("/")) : "",
    kind: frontmatterField(frontmatter, "type") ?? "note",
    tags: tagsRaw.replace(/^\[|\]$/g, "").split(",").map((t) => t.trim()).filter(Boolean),
    content: r.content,
    author: frontmatterField(frontmatter, "author") ?? "",
    aiReview: frontmatter.match(/^\s+review:\s*(\w+)/m)?.[1] ?? null,
  };
}

function toSummary(n: NoteFull): NoteSummary {
  return { id: n.id, title: n.title, path: n.path, folder: n.folder, kind: n.kind, tags: n.tags };
}

function linksIn(content: string): { rel: string; title: string }[] {
  const body = splitFrontmatter(content).body.replace(/```[\s\S]*?```/g, "").replace(/`[^`\n]*`/g, "");
  return [...body.matchAll(/\[\[([^\]\n]+)\]\]/g)].map((m) => parseLinkTarget(m[1]));
}

function randomId(): string {
  const alphabet = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
  let s = "01M";
  for (let i = 0; i < 23; i++) s += alphabet[Math.floor(Math.random() * 32)];
  return s;
}

function slugify(title: string): string {
  const s = normalize(title).replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 80);
  return s || "nota";
}

export function demoBackend(): Backend {
  let opened = false;
  const notes: Raw[] = DEMO.map((r) => ({ ...r }));
  const all = () => notes.map(parse);
  const byTitle = () => new Map(all().map((n) => [normalize(n.title), n]));
  const find = (id: string) => notes.find((r) => parse(r).id === id);

  const vaultInfo = (): VaultInfo => {
    const titles = byTitle();
    let links = 0;
    let unresolved = 0;
    for (const n of all()) for (const l of linksIn(n.content)) titles.has(normalize(l.title)) ? links++ : unresolved++;
    return { root: DEMO_ROOT, name: "cofre-de-exemplo", notes: notes.length, links, unresolved, pendingProposals: 1 };
  };

  return {
    kind: "demo",
    pickFolder: async () => DEMO_ROOT,
    async openVault(path, create) {
      if (path !== DEMO_ROOT && !create) throw NOT_A_VAULT;
      opened = true;
      return vaultInfo();
    },
    currentVault: async () => (opened ? vaultInfo() : null),
    listNotes: async () => all().map(toSummary).sort((a, b) => a.path.localeCompare(b.path)),
    async readNote(id) {
      const r = find(id);
      if (!r) throw "nota não encontrada";
      return parse(r);
    },
    async saveNote(id, content) {
      const r = find(id);
      if (!r) throw "nota não encontrada";
      const fm = splitFrontmatter(content).frontmatter;
      if (!fm) throw "a nota não foi salva: a nota não começa com um bloco de frontmatter (`---`)";
      if (frontmatterField(fm, "id") !== id) throw "a nota não foi salva: o id do frontmatter não pode mudar";
      if (!frontmatterField(fm, "title")) throw "a nota não foi salva: a nota precisa de um título";
      r.content = content;
      return toSummary(parse(r));
    },
    async createNote(title) {
      const t = title.trim();
      if (!t) throw "o título não pode ser vazio";
      if (byTitle().has(normalize(t))) throw `já existe uma nota com o título “${t}”`;
      let path = `notes/${slugify(t)}.md`;
      for (let i = 2; notes.some((r) => r.path === path); i++) path = `notes/${slugify(t)}-${i}.md`;
      const r = { path, content: note(randomId(), "note", t, "", `# ${t}\n`) };
      notes.push(r);
      return toSummary(parse(r));
    },
    async search(query, limit = 20): Promise<Hit[]> {
      const tokens = normalize(query).split(/[^a-z0-9]+/).filter(Boolean);
      if (!tokens.length) return [];
      const scored = all()
        .map((n) => {
          const body = splitFrontmatter(n.content).body;
          const hay = normalize(`${n.title} ${n.tags.join(" ")} ${body}`);
          if (!tokens.every((t) => hay.includes(t))) return null;
          const score = tokens.reduce((s, t) => s + (normalize(n.title).includes(t) ? 10 : 1), 0);
          const flat = body.replace(/\s+/g, " ");
          const at = Math.max(0, normalize(flat).indexOf(tokens[0]) - 30);
          let snippet = (at > 0 ? "…" : "") + flat.slice(at, at + 90);
          for (const t of tokens) {
            const i = normalize(snippet).indexOf(t);
            if (i >= 0) snippet = `${snippet.slice(0, i)}«${snippet.slice(i, i + t.length)}»${snippet.slice(i + t.length)}`;
          }
          return { hit: { id: n.id, title: n.title, path: n.path, snippet }, score };
        })
        .filter((x): x is { hit: Hit; score: number } => x !== null)
        .sort((a, b) => b.score - a.score);
      return scored.slice(0, limit).map((x) => x.hit);
    },
    async links(id): Promise<Links> {
      const titles = byTitle();
      const me = all().find((n) => n.id === id);
      if (!me) throw "nota não encontrada";
      const info = (rel: string, n: NoteFull) => ({ rel, label: relMeta(rel).label, id: n.id, title: n.title });
      const outgoing = linksIn(me.content)
        .map((l) => ({ l, target: titles.get(normalize(l.title)) }))
        .filter((x) => x.target && x.target.id !== id)
        .map((x) => info(x.l.rel, x.target as NoteFull));
      const incoming = all()
        .filter((n) => n.id !== id)
        .flatMap((n) => linksIn(n.content).filter((l) => normalize(l.title) === normalize(me.title)).map((l) => info(l.rel, n)));
      return { outgoing, incoming };
    },
  };
}
