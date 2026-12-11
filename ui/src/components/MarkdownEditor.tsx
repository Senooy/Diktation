import { useEffect, useRef } from "react";
import { EditorState, RangeSetBuilder } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  keymap,
  placeholder as cmPlaceholder,
  ViewPlugin,
  type ViewUpdate,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { markdown } from "@codemirror/lang-markdown";

interface MarkdownEditorProps {
  value: string;
  onChange: (next: string) => void;
  placeholder?: string;
}

function wrapSelection(view: EditorView, marker: string): boolean {
  const { from, to } = view.state.selection.main;
  const selected = view.state.sliceDoc(from, to);
  view.dispatch({
    changes: { from, to, insert: `${marker}${selected}${marker}` },
    selection: {
      anchor: from + marker.length,
      head: to + marker.length,
    },
  });
  return true;
}

const decoH1 = Decoration.line({ class: "cm-md-h1" });
const decoH2 = Decoration.line({ class: "cm-md-h2" });
const decoH3 = Decoration.line({ class: "cm-md-h3" });
const decoQuote = Decoration.line({ class: "cm-md-quote" });
const decoSyntax = Decoration.mark({ class: "cm-md-syntax" });
const decoStrong = Decoration.mark({ class: "cm-md-strong" });
const decoEm = Decoration.mark({ class: "cm-md-em" });
const decoStrike = Decoration.mark({ class: "cm-md-strike" });
const decoCode = Decoration.mark({ class: "cm-md-code" });

function buildMarkdownDecorations(view: EditorView): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  const doc = view.state.doc;

  for (const { from, to } of view.visibleRanges) {
    let pos = from;
    while (pos <= to) {
      const line = doc.lineAt(pos);
      const text = line.text;

      // Block-level styling
      const h1 = /^(#\s)/.exec(text);
      const h2 = /^(##\s)/.exec(text);
      const h3 = /^(###\s)/.exec(text);
      const quote = /^(>\s?)/.exec(text);
      const list = /^(\s*(?:[-*+]|\d+\.)\s(?:\[[ xX]\]\s)?)/.exec(text);

      if (h1) {
        builder.add(line.from, line.from, decoH1);
        builder.add(line.from, line.from + h1[1].length, decoSyntax);
      } else if (h2) {
        builder.add(line.from, line.from, decoH2);
        builder.add(line.from, line.from + h2[1].length, decoSyntax);
      } else if (h3) {
        builder.add(line.from, line.from, decoH3);
        builder.add(line.from, line.from + h3[1].length, decoSyntax);
      } else if (quote) {
        builder.add(line.from, line.from, decoQuote);
        builder.add(line.from, line.from + quote[1].length, decoSyntax);
      } else if (list) {
        builder.add(line.from, line.from + list[1].length, decoSyntax);
      }

      // Inline styling (sorted by offset via single combined regex)
      const inlineRe =
        /(\*\*[^*\n]+\*\*|`[^`\n]+`|~~[^~\n]+~~|(?<!\*)\*[^*\n]+\*(?!\*))/g;
      let m: RegExpExecArray | null;
      while ((m = inlineRe.exec(text)) !== null) {
        const s = line.from + m.index;
        const e = s + m[0].length;
        if (m[0].startsWith("**")) {
          builder.add(s, s + 2, decoSyntax);
          builder.add(s + 2, e - 2, decoStrong);
          builder.add(e - 2, e, decoSyntax);
        } else if (m[0].startsWith("`")) {
          builder.add(s, s + 1, decoSyntax);
          builder.add(s + 1, e - 1, decoCode);
          builder.add(e - 1, e, decoSyntax);
        } else if (m[0].startsWith("~~")) {
          builder.add(s, s + 2, decoSyntax);
          builder.add(s + 2, e - 2, decoStrike);
          builder.add(e - 2, e, decoSyntax);
        } else if (m[0].startsWith("*")) {
          builder.add(s, s + 1, decoSyntax);
          builder.add(s + 1, e - 1, decoEm);
          builder.add(e - 1, e, decoSyntax);
        }
      }

      pos = line.to + 1;
    }
  }
  return builder.finish();
}

const liveMarkdownPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = buildMarkdownDecorations(view);
    }
    update(update: ViewUpdate) {
      if (update.docChanged || update.viewportChanged) {
        this.decorations = buildMarkdownDecorations(update.view);
      }
    }
  },
  { decorations: (v) => v.decorations }
);

export function MarkdownEditor({
  value,
  onChange,
  placeholder = "Prenez vos notes ici en Markdown… (# Titre, **gras**, - [ ] tâche)",
}: MarkdownEditorProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  useEffect(() => {
    if (!hostRef.current) return;
    const state = EditorState.create({
      doc: value,
      extensions: [
        history(),
        markdown(),
        EditorView.lineWrapping,
        liveMarkdownPlugin,
        cmPlaceholder(placeholder),
        keymap.of([
          { key: "Mod-b", run: (v) => wrapSelection(v, "**") },
          { key: "Mod-i", run: (v) => wrapSelection(v, "*") },
          { key: "Mod-e", run: (v) => wrapSelection(v, "`") },
          indentWithTab,
          ...defaultKeymap,
          ...historyKeymap,
        ]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            onChangeRef.current(update.state.doc.toString());
          }
        }),
      ],
    });

    const view = new EditorView({ state, parent: hostRef.current });
    viewRef.current = view;
    return () => {
      view.destroy();
      viewRef.current = null;
    };
    // Mount once per note switch (caller passes key={note.id})
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const current = view.state.doc.toString();
    if (current !== value) {
      view.dispatch({
        changes: { from: 0, to: current.length, insert: value },
      });
    }
  }, [value]);

  return <div ref={hostRef} className="diktation-cm w-full min-h-[280px]" />;
}
