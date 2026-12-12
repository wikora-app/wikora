type Props = {
  demo: boolean;
  busy: boolean;
  error: string | null;
  pendingCreate: string | null;
  onOpen: () => void;
  onConfirmCreate: () => void;
  onCancelCreate: () => void;
};

export function Welcome({ demo, busy, error, pendingCreate, onOpen, onConfirmCreate, onCancelCreate }: Props) {
  return (
    <div className="flex h-full items-center justify-center p-8">
      <div className="w-[460px] max-w-full rounded-2xl border border-line bg-panel p-8 text-center">
        <div className="mx-auto mb-4 flex h-14 w-14 items-center justify-center rounded-2xl bg-accent text-2xl font-bold text-white">
          W
        </div>
        <h1 className="text-xl font-semibold text-white">Wikora</h1>
        <p className="mt-1 text-sm text-muted">Base de conhecimento para humanos e agentes de IA.</p>

        {pendingCreate ? (
          <div className="mt-6 rounded-lg border border-line bg-raised p-4 text-left text-sm">
            <p className="text-slate-200">
              A pasta <span className="font-mono text-xs text-white">{pendingCreate}</span> ainda não é um cofre.
            </p>
            <p className="mt-1 text-xs text-muted">
              Criar um cofre aqui adiciona as pastas <code>notes/</code>, <code>raw/</code> e <code>.wikora/</code>, e duas notas de
              boas-vindas se a pasta não tiver notas.
            </p>
            <div className="mt-3 flex gap-2">
              <button onClick={onConfirmCreate} className="rounded-md bg-accent px-3 py-1.5 text-xs font-medium text-white">
                Criar cofre aqui
              </button>
              <button onClick={onCancelCreate} className="rounded-md border border-line px-3 py-1.5 text-xs text-slate-300">
                Escolher outra pasta
              </button>
            </div>
          </div>
        ) : (
          <button
            disabled={busy}
            onClick={onOpen}
            className="mt-6 w-full rounded-lg bg-accent px-4 py-2.5 text-sm font-medium text-white hover:brightness-110 disabled:opacity-60"
          >
            {demo ? "Abrir cofre de demonstração" : "Abrir ou criar cofre…"}
          </button>
        )}
        {error && <p className="mt-4 text-xs text-rose-300">{error}</p>}
        {demo && (
          <p className="mt-6 text-[11px] text-muted">
            Modo navegador: os dados são de exemplo e ficam só na memória. No aplicativo, o cofre é uma pasta do seu computador.
          </p>
        )}
      </div>
    </div>
  );
}
