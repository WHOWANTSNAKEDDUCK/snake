// Редактор CodeMirror с подсветкой русского DSL и отметками строк выполнения и ошибок.

import { useEffect, useImperativeHandle, useRef, type Ref } from "react";
import { history, historyKeymap, defaultKeymap, indentWithTab } from "@codemirror/commands";
import { EditorState, StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, drawSelection, highlightActiveLine, keymap, lineNumbers } from "@codemirror/view";
import { HighlightStyle, StreamLanguage, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { tags } from "@lezer/highlight";
import type { Command } from "./api";

const language = StreamLanguage.define({
  token(stream) {
    if (stream.eatSpace()) return null;
    if (stream.peek() === "#") { stream.skipToEnd(); return "comment"; }
    if (stream.match(/\d+/)) return "number";
    const word = stream.match(/^[\p{L}]+/u);
    if (!word || word === true) { stream.next(); return null; }
    if (/^(если|иначе|конец|пока|повторить|повторять|всегда|раз|и|или|не)$/.test(word[0])) return "keyword";
    if (/^(вверх|вправо|вниз|влево)$/.test(word[0])) return "atom";
    if (/^(свободно|стена|препятствие|еда|змейка)$/.test(word[0])) return "string";
    return null;
  },
});

const colors = HighlightStyle.define([
  { tag: tags.keyword, color: "#e5bdff" }, { tag: tags.atom, color: "#83e5b3" },
  { tag: tags.string, color: "#f6d184" }, { tag: tags.comment, color: "#a2b3b0", fontStyle: "italic" },
  { tag: tags.number, color: "#88caff" },
]);

type Marks = { error?: number; move?: number };
const changeMarks = StateEffect.define<Marks>();
const lines = StateField.define({
  create: () => Decoration.none,
  update(value, transaction) {
    if (transaction.docChanged) value = Decoration.none;
    for (const effect of transaction.effects) {
      if (!effect.is(changeMarks)) continue;
      const { error, move } = effect.value;
      const mark = (line: number | undefined, className: string) =>
        line && line <= transaction.state.doc.lines
          ? [Decoration.line({ class: className }).range(transaction.state.doc.line(line).from)] : [];
      value = Decoration.set([...mark(move, "executed-line"), ...mark(error, "error-line")], true);
    }
    return value;
  },
  provide: field => EditorView.decorations.from(field),
});

export type EditorHandle = { insert(command: Command): void; focusAt(line: number, column: number): void };

export function Editor({ initial, onChange, marks, editorRef }: {
  initial: string; onChange: (value: string) => void; marks: Marks; editorRef: Ref<EditorHandle>;
}) {
  const host = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const initialDraft = useRef(initial);
  const change = useRef(onChange);
  change.current = onChange;

  useEffect(() => {
    const view = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: initialDraft.current,
        extensions: [
          history(), language, syntaxHighlighting(colors), indentUnit.of("    "), lines,
          lineNumbers(), drawSelection(), highlightActiveLine(),
          EditorView.contentAttributes.of({ "aria-label": "Код алгоритма", spellcheck: "false" }),
          keymap.of([{
            key: "Enter",
            run(editor) {
              const { from, to } = editor.state.selection.main;
              const line = editor.state.doc.lineAt(from);
              const before = line.text.slice(0, from - line.from);
              let indent = before.match(/^\s*/)?.[0] ?? "";
              const opens = /^(если|иначе|пока|повторить|повторять)(\s|$)/.test(before.trimStart());
              const closes = /^(конец|иначе)(\s|$)/.test(before.trimStart());
              if (closes && from === to && from === line.to) {
                const previous = line.number > 1 ? editor.state.doc.line(line.number - 1).text : "";
                const previousIndent = previous.match(/^\s*/)?.[0].length ?? 0;
                if (indent.length >= previousIndent) indent = indent.slice(0, Math.max(0, indent.length - 4));
              }
              const rewrite = closes && from === to && from === line.to;
              const start = rewrite ? line.from : from;
              const prefix = rewrite ? indent + before.trimStart() : "";
              const insert = prefix + "\n" + indent + (opens ? "    " : "");
              editor.dispatch({ changes: { from: start, to, insert }, selection: { anchor: start + insert.length }, scrollIntoView: true, userEvent: "input" });
              return true;
            },
          }, indentWithTab, ...historyKeymap, ...defaultKeymap]),
          // Events: изменения документа передаются в React через onChange.
          EditorView.updateListener.of(update => { if (update.docChanged) change.current(update.state.doc.toString()); }),
        ],
      }),
    });
    viewRef.current = view;
    return () => { view.destroy(); viewRef.current = null; };
  }, []);

  const { error, move } = marks;
  useEffect(() => { viewRef.current?.dispatch({ effects: changeMarks.of({ error, move }) }); }, [error, move]);

  useImperativeHandle(editorRef, () => ({
    insert(command) {
      const view = viewRef.current;
      if (!view) return;
      let { from, to } = view.state.selection.main;
      let insert = command.example;
      if (!command.fragment && from === to) {
        const line = view.state.doc.lineAt(from);
        const indent = line.text.match(/^\s*/)?.[0] ?? "";
        insert = command.example.split("\n").map(text => indent + text).join("\n");
        if (line.text.trim()) {
          from = to = line.to;
          insert = "\n" + insert;
        } else {
          from = line.from;
          to = line.to;
        }
      }
      view.dispatch({ changes: { from, to, insert }, selection: { anchor: from + insert.length }, scrollIntoView: true, userEvent: "input" });
      view.focus();
    },
    focusAt(line, column) {
      const view = viewRef.current;
      if (!view) return;
      const target = view.state.doc.line(Math.min(line, view.state.doc.lines));
      const offset = [...target.text].slice(0, column - 1).join("").length;
      view.dispatch({ selection: { anchor: target.from + offset }, scrollIntoView: true });
      view.focus();
    },
  }), []);

  return <div className="code-host" ref={host} />;
}
