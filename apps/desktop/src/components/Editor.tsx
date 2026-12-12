import { useEffect, useRef } from "react";
import { EditorView, basicSetup } from "codemirror";
import { EditorState } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { markdown } from "@codemirror/lang-markdown";
import { oneDark } from "@codemirror/theme-one-dark";

type Props = {
  /** Muda quando outra nota é aberta (recria o editor). */
  docKey: string;
  initial: string;
  onChange: (text: string) => void;
  onSave: () => void;
};

const theme = EditorView.theme({
  "&": { backgroundColor: "transparent" },
  ".cm-gutters": { backgroundColor: "transparent", borderRight: "1px solid #222b3e", color: "#4b5875" },
  ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "rgba(124, 92, 255, 0.07)" },
  "&.cm-focused .cm-cursor": { borderLeftColor: "#a78bfa" },
});

export function Editor({ docKey, initial, onChange, onSave }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const change = useRef(onChange);
  const save = useRef(onSave);
  change.current = onChange;
  save.current = onSave;

  useEffect(() => {
    if (!host.current) return;
    const view = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: initial,
        extensions: [
          basicSetup,
          markdown(),
          oneDark,
          theme,
          EditorView.lineWrapping,
          keymap.of([{ key: "Mod-s", preventDefault: true, run: () => (save.current(), true) }]),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) change.current(u.state.doc.toString());
          }),
        ],
      }),
    });
    view.focus();
    return () => view.destroy();
    // O editor é recriado só quando outra nota é aberta; o texto inicial vem dela.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [docKey]);

  return <div ref={host} className="h-full overflow-hidden" data-testid="editor" />;
}
