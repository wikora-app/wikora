import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { NOT_A_VAULT, createBackend, errorMessage } from "./api";
import type { Backend, Links, NoteFull, NoteSummary, VaultInfo } from "./api";
import { Editor } from "./components/Editor";
import { LinksPanel } from "./components/LinksPanel";
import { Preview } from "./components/Preview";
import { SearchPalette } from "./components/SearchPalette";
import { Sidebar } from "./components/Sidebar";
import { Welcome } from "./components/Welcome";

type Mode = "edit" | "split" | "preview";
type SaveState = "saved" | "dirty" | "saving" | "error";
type Toast = { text: string; action?: { label: string; run: () => void } };

const MODES: { id: Mode; label: string }[] = [
  { id: "edit", label: "Editar" },
  { id: "split", label: "Dividir" },
  { id: "preview", label: "Ler" },
];

const SAVE_LABEL: Record<SaveState, string> = {
  saved: "Salvo",
  dirty: "Alterações não salvas",
  saving: "Salvando…",
  error: "Não foi salvo",
};

export default function App() {
  const [backend, setBackend] = useState<Backend | null>(null);
  const [vault, setVault] = useState<VaultInfo | null>(null);
  const [notes, setNotes] = useState<NoteSummary[]>([]);
  const [note, setNote] = useState<NoteFull | null>(null);
  const [draft, setDraft] = useState("");
  const [links, setLinks] = useState<Links | null>(null);
  const [mode, setMode] = useState<Mode>("split");
  const [saveState, setSaveState] = useState<SaveState>("saved");
  const [saveError, setSaveError] = useState<string | null>(null);
  const [searchOpen, setSearchOpen] = useState(false);
  const [toast, setToast] = useState<Toast | null>(null);
  const [welcome, setWelcome] = useState<{ busy: boolean; error: string | null; pending: string | null }>({
    busy: false,
    error: null,
    pending: null,
  });

  const draftRef = useRef("");
  const noteRef = useRef<NoteFull | null>(null);
  const dirtyRef = useRef(false);
  const timer = useRef<number | undefined>(undefined);
  const booted = useRef(false);

  const titles = useMemo(() => new Set(notes.map((n) => n.title.toLowerCase())), [notes]);
  const exists = useCallback((title: string) => titles.has(title.trim().toLowerCase()), [titles]);

  const refreshMeta = useCallback(async (b: Backend, id?: string) => {
    const [list, info] = await Promise.all([b.listNotes(), b.currentVault()]);
    setNotes(list);
    if (info) setVault(info);
    if (id) setLinks(await b.links(id).catch(() => null));
  }, []);

  const saveNow = useCallback(async (): Promise<boolean> => {
    const b = backend;
    const current = noteRef.current;
    if (!b || !current || !dirtyRef.current) return true;
    window.clearTimeout(timer.current);
    setSaveState("saving");
    try {
      await b.saveNote(current.id, draftRef.current);
      dirtyRef.current = false;
      setSaveState("saved");
      setSaveError(null);
      await refreshMeta(b, current.id);
      return true;
    } catch (e) {
      setSaveState("error");
      setSaveError(errorMessage(e));
      return false;
    }
  }, [backend, refreshMeta]);

  const openNote = useCallback(
    async (id: string, b: Backend | null = backend) => {
      if (!b) return;
      if (dirtyRef.current && !(await saveNow())) {
        setToast({ text: "A nota atual tem um erro e não foi salva. Corrija antes de trocar de nota." });
        return;
      }
      try {
        const full = await b.readNote(id);
        noteRef.current = full;
        draftRef.current = full.content;
        dirtyRef.current = false;
        setNote(full);
        setDraft(full.content);
        setSaveState("saved");
        setSaveError(null);
        setLinks(await b.links(id).catch(() => null));
      } catch (e) {
        setToast({ text: errorMessage(e) });
      }
    },
    [backend, saveNow],
  );

  const enterVault = useCallback(
    async (b: Backend, info: VaultInfo) => {
      setVault(info);
      const list = await b.listNotes();
      setNotes(list);
      setNote(null);
      noteRef.current = null;
      if (list.length) await openNote(list[0].id, b);
    },
    [openNote],
  );

  useEffect(() => {
    if (booted.current) return;
    booted.current = true;
    void createBackend().then(async (b) => {
      setBackend(b);
      const info = await b.currentVault().catch(() => null);
      if (info) await enterVault(b, info);
    });
  }, [enterVault]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setSearchOpen(true);
      }
      if (mod && e.key.toLowerCase() === "e") {
        e.preventDefault();
        setMode((m) => (m === "edit" ? "preview" : m === "preview" ? "split" : "edit"));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  function onEdit(text: string) {
    draftRef.current = text;
    dirtyRef.current = true;
    setDraft(text);
    setSaveState("dirty");
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void saveNow(), 1200);
  }

  async function createNote(title: string): Promise<boolean> {
    if (!backend) return false;
    try {
      const created = await backend.createNote(title);
      await refreshMeta(backend);
      await openNote(created.id);
      return true;
    } catch (e) {
      setToast({ text: errorMessage(e) });
      return false;
    }
  }

  function openByTitle(title: string) {
    const found = notes.find((n) => n.title.toLowerCase() === title.trim().toLowerCase());
    if (found) {
      void openNote(found.id);
      return;
    }
    setToast({
      text: `A nota “${title}” ainda não existe.`,
      action: { label: "Criar nota", run: () => void createNote(title) },
    });
  }

  async function chooseVault() {
    if (!backend) return;
    const path = await backend.pickFolder();
    if (!path) return;
    setWelcome({ busy: true, error: null, pending: null });
    try {
      await enterVault(backend, await backend.openVault(path, false));
      setWelcome({ busy: false, error: null, pending: null });
    } catch (e) {
      const msg = errorMessage(e);
      setWelcome({ busy: false, error: msg === NOT_A_VAULT ? null : msg, pending: msg === NOT_A_VAULT ? path : null });
    }
  }

  async function confirmCreate() {
    if (!backend || !welcome.pending) return;
    try {
      await enterVault(backend, await backend.openVault(welcome.pending, true));
      setWelcome({ busy: false, error: null, pending: null });
    } catch (e) {
      setWelcome({ busy: false, error: errorMessage(e), pending: null });
    }
  }

  async function switchVault() {
    if (await saveNow()) {
      setVault(null);
      setNote(null);
      noteRef.current = null;
    }
  }

  if (!backend) return <div className="flex h-full items-center justify-center text-sm text-muted">Abrindo o Wikora…</div>;

  if (!vault) {
    return (
      <Welcome
        demo={backend.kind === "demo"}
        busy={welcome.busy}
        error={welcome.error}
        pendingCreate={welcome.pending}
        onOpen={() => void chooseVault()}
        onConfirmCreate={() => void confirmCreate()}
        onCancelCreate={() => setWelcome({ busy: false, error: null, pending: null })}
      />
    );
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-line bg-panel px-4">
        <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-accent text-sm font-bold text-white">W</div>
        <div className="min-w-0">
          <div className="truncate text-sm font-semibold text-white">{vault.name}</div>
        </div>
        <button
          onClick={() => setSearchOpen(true)}
          className="ml-4 flex w-80 items-center justify-between rounded-lg border border-line bg-raised px-3 py-1.5 text-xs text-muted hover:border-accent/60"
        >
          <span>Buscar no cofre…</span>
          <kbd className="rounded bg-line px-1.5 py-0.5 text-[10px] text-slate-300">Ctrl K</kbd>
        </button>
        <div className="ml-auto flex items-center gap-2">
          {backend.kind === "demo" && (
            <span className="rounded-full border border-amber-400/40 px-2 py-0.5 text-[11px] text-amber-300">demonstração</span>
          )}
          <div className="flex rounded-lg border border-line p-0.5">
            {MODES.map((m) => (
              <button
                key={m.id}
                onClick={() => setMode(m.id)}
                className={`rounded-md px-2.5 py-1 text-xs ${mode === m.id ? "bg-accent text-white" : "text-slate-300 hover:text-white"}`}
              >
                {m.label}
              </button>
            ))}
          </div>
          <button onClick={() => void switchVault()} className="rounded-lg border border-line px-2.5 py-1.5 text-xs text-slate-300 hover:text-white">
            Trocar cofre
          </button>
        </div>
      </header>

      <div className="flex min-h-0 flex-1">
        <Sidebar notes={notes} selectedId={note?.id ?? null} onSelect={(id) => void openNote(id)} onCreate={createNote} />

        <main className="flex min-w-0 flex-1 flex-col">
          {note ? (
            <>
              <div className="flex h-11 shrink-0 items-center gap-3 border-b border-line px-5">
                <h1 className="truncate text-sm font-semibold text-white">{note.title}</h1>
                <span className="truncate font-mono text-[11px] text-muted">{note.path}</span>
                <span
                  className={`ml-auto shrink-0 text-[11px] ${
                    saveState === "error" ? "text-rose-300" : saveState === "saved" ? "text-emerald-300/80" : "text-amber-300"
                  }`}
                  title={saveError ?? undefined}
                >
                  {SAVE_LABEL[saveState]}
                </span>
              </div>
              {saveState === "error" && saveError && (
                <div className="border-b border-rose-500/30 bg-rose-500/10 px-5 py-2 text-xs text-rose-200">{saveError}</div>
              )}
              <div className={`grid min-h-0 flex-1 ${mode === "split" ? "grid-cols-2" : "grid-cols-1"}`}>
                {mode !== "preview" && (
                  <div className={`min-h-0 ${mode === "split" ? "border-r border-line" : ""}`}>
                    <Editor docKey={note.id} initial={note.content} onChange={onEdit} onSave={() => void saveNow()} />
                  </div>
                )}
                {mode !== "edit" && (
                  <div className="min-h-0">
                    <Preview content={draft} exists={exists} onOpenLink={openByTitle} />
                  </div>
                )}
              </div>
            </>
          ) : (
            <div className="flex flex-1 items-center justify-center text-sm text-muted">Escolha ou crie uma nota.</div>
          )}
        </main>

        {note && <LinksPanel note={note} links={links} onOpen={(id) => void openNote(id)} />}
      </div>

      <footer className="flex h-7 shrink-0 items-center gap-4 border-t border-line bg-panel px-4 text-[11px] text-muted">
        <span>{vault.notes} notas</span>
        <span>{vault.links} links</span>
        {vault.unresolved > 0 && <span className="text-rose-300/80">{vault.unresolved} quebrado(s)</span>}
        {vault.pendingProposals > 0 && <span className="text-amber-300">{vault.pendingProposals} proposta(s) pendente(s)</span>}
        <span className="ml-auto truncate font-mono" title={vault.root}>
          {vault.root}
        </span>
      </footer>

      {searchOpen && (
        <SearchPalette
          backend={backend}
          onClose={() => setSearchOpen(false)}
          onOpen={(id) => {
            setSearchOpen(false);
            void openNote(id);
          }}
        />
      )}

      {toast && (
        <div className="fixed bottom-10 left-1/2 z-50 flex -translate-x-1/2 items-center gap-3 rounded-lg border border-line bg-raised px-4 py-2.5 text-sm text-slate-200 shadow-xl">
          <span>{toast.text}</span>
          {toast.action && (
            <button
              onClick={() => {
                toast.action?.run();
                setToast(null);
              }}
              className="rounded-md bg-accent px-2.5 py-1 text-xs font-medium text-white"
            >
              {toast.action.label}
            </button>
          )}
          <button onClick={() => setToast(null)} className="text-xs text-muted hover:text-white" aria-label="Fechar aviso">
            ✕
          </button>
        </div>
      )}
    </div>
  );
}
