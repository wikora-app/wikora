// Ponte entre a interface e o núcleo do Wikora. No aplicativo (Tauri) chama os comandos em
// Rust; no navegador comum usa um cofre de demonstração em memória, útil para desenvolver a
// interface sem compilar o app.

export type VaultInfo = {
  root: string;
  name: string;
  notes: number;
  links: number;
  unresolved: number;
  pendingProposals: number;
};

export type NoteSummary = {
  id: string;
  title: string;
  path: string;
  folder: string;
  kind: string;
  tags: string[];
};

export type NoteFull = NoteSummary & {
  content: string;
  author: string;
  aiReview: string | null;
};

export type Hit = { id: string; title: string; path: string; snippet: string };
export type LinkInfo = { rel: string; label: string; id: string; title: string };
export type Links = { outgoing: LinkInfo[]; incoming: LinkInfo[] };

export interface Backend {
  readonly kind: "tauri" | "demo";
  pickFolder(): Promise<string | null>;
  openVault(path: string, create: boolean): Promise<VaultInfo>;
  currentVault(): Promise<VaultInfo | null>;
  listNotes(): Promise<NoteSummary[]>;
  readNote(id: string): Promise<NoteFull>;
  saveNote(id: string, content: string): Promise<NoteSummary>;
  createNote(title: string): Promise<NoteSummary>;
  search(query: string, limit?: number): Promise<Hit[]>;
  links(id: string): Promise<Links>;
}

/** Erro devolvido quando a pasta escolhida ainda não é um cofre. */
export const NOT_A_VAULT = "NOT_A_VAULT";

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function tauriBackend(): Promise<Backend> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { open } = await import("@tauri-apps/plugin-dialog");
  return {
    kind: "tauri",
    async pickFolder() {
      const chosen = await open({ directory: true, multiple: false, title: "Escolha a pasta do cofre" });
      return typeof chosen === "string" ? chosen : null;
    },
    openVault: (path, create) => invoke<VaultInfo>("open_vault", { path, create }),
    currentVault: () => invoke<VaultInfo | null>("current_vault"),
    listNotes: () => invoke<NoteSummary[]>("list_notes"),
    readNote: (id) => invoke<NoteFull>("read_note", { id }),
    saveNote: (id, content) => invoke<NoteSummary>("save_note", { id, content }),
    createNote: (title) => invoke<NoteSummary>("create_note", { title }),
    search: (query, limit) => invoke<Hit[]>("search", { query, limit }),
    links: (id) => invoke<Links>("note_links", { id }),
  };
}

export async function createBackend(): Promise<Backend> {
  if (isTauri) return tauriBackend();
  const { demoBackend } = await import("./mock");
  return demoBackend();
}

export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
