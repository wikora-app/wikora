import { useMemo, useState } from "react";
import type { NoteSummary } from "../api";

type Props = {
  notes: NoteSummary[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onCreate: (title: string) => Promise<boolean>;
};

export function Sidebar({ notes, selectedId, onSelect, onCreate }: Props) {
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [creating, setCreating] = useState(false);
  const [title, setTitle] = useState("");
  const [filter, setFilter] = useState("");

  const groups = useMemo(() => {
    const f = filter.trim().toLowerCase();
    const map = new Map<string, NoteSummary[]>();
    for (const n of notes) {
      if (f && !n.title.toLowerCase().includes(f)) continue;
      const key = n.folder || "(raiz)";
      map.set(key, [...(map.get(key) ?? []), n]);
    }
    return [...map.entries()].sort(([a], [b]) => a.localeCompare(b));
  }, [notes, filter]);

  async function submit() {
    if (!title.trim()) return;
    if (await onCreate(title.trim())) {
      setTitle("");
      setCreating(false);
    }
  }

  return (
    <aside className="flex h-full w-64 shrink-0 flex-col border-r border-line bg-panel">
      <div className="space-y-2 border-b border-line p-3">
        <input
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder="Filtrar notas…"
          className="w-full rounded-md border border-line bg-raised px-2.5 py-1.5 text-xs text-slate-200 outline-none focus:border-accent"
        />
        {creating ? (
          <div className="flex gap-1.5">
            <input
              autoFocus
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void submit();
                if (e.key === "Escape") setCreating(false);
              }}
              placeholder="Título da nota"
              className="min-w-0 flex-1 rounded-md border border-accent bg-raised px-2.5 py-1.5 text-xs text-white outline-none"
            />
            <button onClick={() => void submit()} className="rounded-md bg-accent px-2.5 text-xs font-medium text-white">
              Criar
            </button>
          </div>
        ) : (
          <button
            onClick={() => setCreating(true)}
            className="w-full rounded-md bg-accent/90 px-2.5 py-1.5 text-xs font-medium text-white hover:bg-accent"
          >
            + Nova nota
          </button>
        )}
      </div>
      <nav className="flex-1 overflow-y-auto p-2 text-sm">
        {groups.map(([folder, items]) => (
          <div key={folder} className="mb-2">
            <button
              onClick={() => setCollapsed((c) => ({ ...c, [folder]: !c[folder] }))}
              className="flex w-full items-center gap-1.5 rounded px-1.5 py-1 text-left text-[11px] font-semibold uppercase tracking-wide text-muted hover:text-slate-200"
            >
              <span className="w-3">{collapsed[folder] ? "▸" : "▾"}</span>
              {folder}
              <span className="ml-auto font-normal">{items.length}</span>
            </button>
            {!collapsed[folder] &&
              items.map((n) => (
                <button
                  key={n.id}
                  onClick={() => onSelect(n.id)}
                  title={n.path}
                  className={`block w-full truncate rounded-md px-2 py-1 pl-6 text-left text-[13px] ${
                    n.id === selectedId ? "bg-accent/20 text-white" : "text-slate-300 hover:bg-raised"
                  }`}
                >
                  {n.title}
                </button>
              ))}
          </div>
        ))}
        {groups.length === 0 && <p className="px-2 py-4 text-xs text-muted">Nenhuma nota encontrada.</p>}
      </nav>
    </aside>
  );
}
