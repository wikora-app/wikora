import { useEffect, useState } from "react";
import type { Backend, Hit } from "../api";

type Props = {
  backend: Backend;
  onOpen: (id: string) => void;
  onClose: () => void;
};

/** Busca rápida (Ctrl+K): ignora acentos e aceita começo de palavra. */
export function SearchPalette({ backend, onOpen, onClose }: Props) {
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<Hit[]>([]);
  const [active, setActive] = useState(0);

  useEffect(() => {
    let alive = true;
    const t = setTimeout(async () => {
      const found = query.trim() ? await backend.search(query, 12).catch(() => []) : [];
      if (alive) {
        setHits(found);
        setActive(0);
      }
    }, 120);
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [query, backend]);

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/60 pt-24" onMouseDown={onClose}>
      <div
        className="w-[640px] max-w-[92vw] overflow-hidden rounded-xl border border-line bg-raised shadow-2xl"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <input
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") onClose();
            if (e.key === "ArrowDown") setActive((a) => Math.min(a + 1, hits.length - 1));
            if (e.key === "ArrowUp") setActive((a) => Math.max(a - 1, 0));
            if (e.key === "Enter" && hits[active]) onOpen(hits[active].id);
          }}
          placeholder="Buscar no cofre…"
          className="w-full border-b border-line bg-transparent px-4 py-3 text-sm text-white outline-none"
        />
        <ul className="max-h-[50vh] overflow-y-auto p-1.5">
          {hits.map((h, i) => (
            <li key={h.id}>
              <button
                onMouseEnter={() => setActive(i)}
                onClick={() => onOpen(h.id)}
                className={`block w-full rounded-lg px-3 py-2 text-left ${i === active ? "bg-accent/20" : ""}`}
              >
                <div className="flex items-baseline justify-between gap-3">
                  <span className="truncate text-sm text-white">{h.title}</span>
                  <span className="shrink-0 font-mono text-[10px] text-muted">{h.path}</span>
                </div>
                <div className="mt-0.5 truncate text-xs text-slate-400">
                  {h.snippet.split(/(«[^»]*»)/).map((part, j) =>
                    part.startsWith("«") ? (
                      <mark key={j} className="rounded bg-accent/30 px-0.5 text-white">
                        {part.slice(1, -1)}
                      </mark>
                    ) : (
                      <span key={j}>{part}</span>
                    ),
                  )}
                </div>
              </button>
            </li>
          ))}
          {query.trim() && hits.length === 0 && <li className="px-3 py-3 text-xs text-muted">Nada encontrado.</li>}
          {!query.trim() && <li className="px-3 py-3 text-xs text-muted">Digite para buscar em títulos, tags e texto.</li>}
        </ul>
      </div>
    </div>
  );
}
