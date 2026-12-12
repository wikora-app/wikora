// Renderização segura de Markdown para a visualização: todo HTML do texto é escapado antes de
// aplicar a formatação, então conteúdo vindo de agentes não executa nada na janela.

export type RelMeta = { label: string; color: string };

export const RELATIONS: Record<string, RelMeta> = {
  related: { label: "relacionado", color: "#7c8aa5" },
  "depends-on": { label: "depende de", color: "#e58f5b" },
  supports: { label: "reforça", color: "#4cc38a" },
  contradicts: { label: "contradiz", color: "#f0616d" },
  "derived-from": { label: "derivado de", color: "#5b9cf5" },
  "part-of": { label: "parte de", color: "#b58cf0" },
  supersedes: { label: "substitui", color: "#d9b44a" },
  answers: { label: "responde a", color: "#4fd1c5" },
};

export function relMeta(rel: string): RelMeta {
  return RELATIONS[rel] ?? RELATIONS.related;
}

/** Separa o frontmatter (`---`…`---`) do corpo. */
export function splitFrontmatter(text: string): { frontmatter: string; body: string } {
  const m = text.match(/^﻿?---\r?\n([\s\S]*?)\r?\n---\r?\n?/);
  if (!m) return { frontmatter: "", body: text };
  return { frontmatter: m[1], body: text.slice(m[0].length) };
}

/** Lê `relação::Título` (relação conhecida) ou só o título. */
export function parseLinkTarget(raw: string): { rel: string; title: string } {
  const t = raw.split("|")[0].trim();
  const m = t.match(/^([a-z][a-z-]*)::(.+)$/i);
  if (m && RELATIONS[m[1].toLowerCase()]) return { rel: m[1].toLowerCase(), title: m[2].trim() };
  return { rel: "related", title: t };
}

function escapeHtml(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

/**
 * Converte Markdown em HTML. `exists(title)` diz se a nota do link existe (links quebrados
 * ficam marcados). Atributos com o título usam escape próprio.
 */
export function renderMarkdown(md: string, exists: (title: string) => boolean): string {
  const codeBlocks: string[] = [];
  let html = escapeHtml(md).replace(/```[^\n]*\n([\s\S]*?)```/g, (_, code: string) => {
    codeBlocks.push(`<pre><code>${code.replace(/\n$/, "")}</code></pre>`);
    return `\u0000${codeBlocks.length - 1}\u0000`;
  });
  const inlineCode: string[] = [];
  html = html.replace(/`([^`\n]+)`/g, (_, code: string) => {
    inlineCode.push(`<code>${code}</code>`);
    return `\u0001${inlineCode.length - 1}\u0001`;
  });
  html = html.replace(/\[\[([^\]\n]+)\]\]/g, (_, inner: string) => {
    const label = inner.includes("|") ? inner.split("|").slice(1).join("|").trim() : "";
    const { rel, title } = parseLinkTarget(inner);
    const meta = relMeta(rel);
    const relTag = rel !== "related" ? `<span class="rel" style="color:${meta.color}">${meta.label}</span>` : "";
    const missing = exists(decodeEntities(title)) ? "" : " missing";
    return `<a class="wikilink${missing}" data-title="${title}" title="${meta.label}">${relTag}${label || title}</a>`;
  });
  html = html
    .replace(/^###### (.+)$/gm, "<h6>$1</h6>")
    .replace(/^##### (.+)$/gm, "<h5>$1</h5>")
    .replace(/^#### (.+)$/gm, "<h4>$1</h4>")
    .replace(/^### (.+)$/gm, "<h3>$1</h3>")
    .replace(/^## (.+)$/gm, "<h2>$1</h2>")
    .replace(/^# (.+)$/gm, "<h1>$1</h1>")
    .replace(/^&gt; ?(.*)$/gm, "<blockquote>$1</blockquote>")
    .replace(/\*\*([^*\n]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*])\*([^*\n]+)\*/g, "$1<em>$2</em>");
  html = html.replace(/(?:^[-*] .+(?:\n|$))+/gm, (block) => {
    const items = block.trim().split("\n").map((l) => `<li>${l.replace(/^[-*] /, "")}</li>`).join("");
    return `<ul>${items}</ul>\n\n`;
  });
  html = html
    .split(/\n{2,}/)
    .map((chunk) => {
      const t = chunk.trim();
      if (!t) return "";
      if (/^(<h\d|<ul|<blockquote|\u0000)/.test(t)) return t;
      return `<p>${t.replace(/\n/g, "<br/>")}</p>`;
    })
    .join("\n");
  html = html.replace(/\u0001(\d+)\u0001/g, (_, i: string) => inlineCode[Number(i)]);
  return html.replace(/\u0000(\d+)\u0000/g, (_, i: string) => codeBlocks[Number(i)]);
}

function decodeEntities(s: string): string {
  return s.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
}

/** Lê o título do frontmatter, se houver. */
export function frontmatterField(frontmatter: string, key: string): string | null {
  const m = frontmatter.match(new RegExp(`^${key}:\\s*(.+)$`, "m"));
  return m ? m[1].trim().replace(/^["']|["']$/g, "") : null;
}
