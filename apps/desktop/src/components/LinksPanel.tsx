import type { LinkInfo, Links, NoteFull } from "../api";
import { relMeta } from "../markdown";

type Props = {
  note: NoteFull;
  links: Links | null;
  onOpen: (id: string) => void;
};

function LinkList({ items, arrow, onOpen }: { items: LinkInfo[]; arrow: string; onOpen: (id: string) => void }) {
  if (!items.length) return <p className="px-1 text-xs text-muted">Nenhum link.</p>;
  return (
    <ul className="space-y-1">
      {items.map((l, i) => (
        <li key={`${l.id}-${l.rel}-${i}`}>
          <button
            onClick={() => onOpen(l.id)}
            className="flex w-full items-baseline gap-2 rounded-md px-1.5 py-1 text-left text-[13px] hover:bg-raised"
          >
            <span className="shrink-0 text-[10px] font-semibold" style={{ color: relMeta(l.rel).color }}>
              {arrow} {l.label}
            </span>
            <span className="truncate text-slate-200">{l.title}</span>
          </button>
        </li>
      ))}
    </ul>
  );
}

export function LinksPanel({ note, links, onOpen }: Props) {
  return (
    <aside className="hidden h-full w-72 shrink-0 flex-col overflow-y-auto border-l border-line bg-panel p-4 xl:flex">
      <h2 className="text-[11px] font-semibold uppercase tracking-wide text-muted">Nota</h2>
      <dl className="mt-2 space-y-1 text-xs">
        <div className="flex gap-2">
          <dt className="w-14 text-muted">Tipo</dt>
          <dd className="text-slate-200">{note.kind}</dd>
        </div>
        <div className="flex gap-2">
          <dt className="w-14 text-muted">Autor</dt>
          <dd className="truncate text-slate-200">{note.author || "—"}</dd>
        </div>
        <div className="flex gap-2">
          <dt className="w-14 text-muted">Arquivo</dt>
          <dd className="truncate font-mono text-[11px] text-slate-300" title={note.path}>
            {note.path}
          </dd>
        </div>
      </dl>
      <div className="mt-2 flex flex-wrap gap-1">
        {note.tags.map((t) => (
          <span key={t} className="rounded-full border border-agent/30 bg-agent/10 px-2 py-0.5 text-[11px] text-sky-300">
            {t}
          </span>
        ))}
        {note.aiReview && (
          <span className="rounded-full border border-agent/40 px-2 py-0.5 text-[11px] text-agent">
            IA · {note.aiReview === "accepted" ? "revisada" : note.aiReview === "pending" ? "pendente" : note.aiReview}
          </span>
        )}
      </div>

      <h2 className="mt-6 text-[11px] font-semibold uppercase tracking-wide text-muted">Sai para</h2>
      <div className="mt-2">
        <LinkList items={links?.outgoing ?? []} arrow="→" onOpen={onOpen} />
      </div>
      <h2 className="mt-5 text-[11px] font-semibold uppercase tracking-wide text-muted">Recebe de</h2>
      <div className="mt-2">
        <LinkList items={links?.incoming ?? []} arrow="←" onOpen={onOpen} />
      </div>
    </aside>
  );
}
