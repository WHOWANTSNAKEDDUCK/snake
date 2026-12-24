// Редактор CodeMirror с подсветкой русского DSL и отметками строк выполнения и ошибок.

import { useEffect, useImperativeHandle, useRef, type Ref } from "react";
import { history, historyKeymap, defaultKeymap, indentWithTab } from "@codemirror/commands";
import { Compartment, EditorState, StateEffect, StateField } from "@codemirror/state";
import { Decoration, EditorView, drawSelection, highlightActiveLine, keymap, lineNumbers } from "@codemirror/view";
import { HighlightStyle, StreamLanguage, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { acceptCompletion, autocompletion, completionKeymap, currentCompletions, insertCompletionText, pickedCompletion, type Completion, type CompletionContext } from "@codemirror/autocomplete";
import { tags } from "@lezer/highlight";
import type { Command } from "./api";

const words = {
  keyword: "если иначе конец повторить раз для каждого из и или не",
  atom: "вперед налево направо",
  builtin: "клетка модуль количество есть_голова",
  variableName: "еда соперники свое_тело",
  string: "нет истина ложь свободно стена яблоко пища своя_голова тело_свое голова_соперника тело_соперника невидимо",
} as const;
const members = ["x", "y", "id", "голова", "тело"];
const tokens = new Map(Object.entries(words).flatMap(([kind, list]) => list.split(" ").map(word => [word, kind] as const)));
const language = StreamLanguage.define({
  token(stream) {
    if (stream.eatSpace()) return null;
    if (stream.peek() === "#") { stream.skipToEnd(); return "comment"; }
    if (stream.match(/^\d+/)) return "number";
    if (stream.match(/^(?:!=|<=|>=|[=<>+*/%\-])/)) return "operator";
    const word = stream.match(/^[\p{L}_][\p{L}\p{N}_]*/u);
    if (!word || word === true) { stream.next(); return null; }
    if (stream.string[stream.start - 1] === ".") return "propertyName";
    return tokens.get(word[0].toLowerCase().replaceAll("ё", "е")) ?? "variableName";
  },
});

const colors = HighlightStyle.define([
  { tag: tags.keyword, color: "#e5bdff" }, { tag: tags.atom, color: "#83e5b3" },
  { tag: tags.string, color: "#f6d184" }, { tag: tags.comment, color: "#a2b3b0", fontStyle: "italic" },
  { tag: tags.number, color: "#88caff" }, { tag: tags.operator, color: "#f1b3c9" },
  { tag: tags.propertyName, color: "#b2ddd7" }, { tag: tags.standard(tags.variableName), color: "#7edce8" },
]);

// Подсказки берут примеры из справочника текущего уровня и имена из самого алгоритма.
function suggestions(context: CompletionContext, commands?: Command[]) {
  const { pos, state } = context;
  const line = state.doc.lineAt(pos);
  if (line.text.slice(0, pos - line.from).includes("#")) return null;
  const match = context.matchBefore(/[\p{L}\p{N}_]*/u);
  if (!match) return null;
  const property = state.doc.sliceString(Math.max(0, match.from - 1), match.from) === ".";
  if (!property && (!context.explicit && match.from === pos || /^\d/.test(match.text))) return null;
  // Свойства объекта не предлагаются после отдельной точки или числового литерала.
  if (property) {
    const beforeDot = line.text.slice(0, match.from - line.from - 1);
    if (!/[\p{L}\p{N}_\])]/u.test(beforeDot.slice(-1)) ||
        /(?:^|[^\p{L}\p{N}_])\d+$/u.test(beforeDot)) return null;
  }
  const options = new Map<string, Completion>();
  const add = (label: string, type: string, detail?: string, insertion?: string) =>
    options.set(label, { label, type, detail, apply(view, completion, from, to) {
      // В середине уже набранного слова заменяем его целиком, не дублируя суффикс.
      // Фильтрация по-прежнему использует только префикс перед курсором.
      const currentLine = view.state.doc.lineAt(to);
      const tail = view.state.doc.sliceString(to, currentLine.to).match(/^[\p{L}\p{N}_]*/u)?.[0] ?? "";
      const end = Math.max(to + tail.length, to === view.state.selection.main.from ? view.state.selection.main.to : to);
      view.dispatch({
        ...insertCompletionText(view.state, insertion ?? label, from, end),
        annotations: pickedCompletion.of(completion),
      });
    } });
  if (property) members.forEach(name => add(name, "property"));
  else {
    const supports = (word: string) => !commands || commands.some(entry =>
      entry.example.match(/[\p{L}_][\p{L}\p{N}_]*/gu)?.includes(word));
    words.atom.split(" ").forEach(name => add(name, "keyword", name === "вперед" ? "сохранить курс" : "относительный поворот"));
    add("вперёд", "keyword", "сохранить курс");
    words.variableName.split(" ").forEach(name => add(name, "variable", "данные текущего шага"));
    words.string.split(" ").forEach(name => add(name, "constant"));
    words.builtin.split(" ").forEach(name => add(name, "function"));
    for (const word of words.keyword.split(" ")) {
      const probe = ["и", "или", "не"].includes(word) ? "и" : word;
      if (supports(probe)) add(word, "keyword");
    }
    const leading = line.text.slice(0, match.from - line.from);
    for (const entry of commands ?? []) {
      if (!entry.example || entry.example === entry.name || leading.trim() && !entry.fragment) continue;
      const indent = leading.match(/^\s*/)?.[0] ?? "";
      add("Пример: " + entry.name, "text", entry.category, entry.example.replaceAll("\n", "\n" + indent));
    }
    const source = state.doc.toString().replace(/#.*$/gm, "");
    for (const name of source.matchAll(/(?:^\s*|для\s+каждого\s+)([\p{L}_][\p{L}\p{N}_]*)(?:\s*=(?!=)|\s+из\s+)/gmu)) {
      if (!tokens.has(name[1])) add(name[1], "variable", "твоя переменная");
    }
  }
  return { from: match.from, options: [...options.values()], validFor: /^[\p{L}\p{N}_]*$/u };
}

// Парсер считает логические Unicode-символы и игнорирует один ведущий BOM.
// CodeMirror хранит его в документе, поэтому первую видимую букву смещаем на один.
function logicalColumnIndex(chars: string[], line: number, column: number) {
  return Math.max(0, column - 1) + (line === 1 && chars[0] === "\uFEFF" ? 1 : 0);
}

type Marks = { error?: number; column?: number; move?: number };
const changeMarks = StateEffect.define<Marks>();
const lines = StateField.define({
  create: () => Decoration.none,
  update(value, transaction) {
    if (transaction.docChanged) value = Decoration.none;
    for (const effect of transaction.effects) {
      if (!effect.is(changeMarks)) continue;
      const { error, column, move } = effect.value;
      const mark = (line: number | undefined, className: string) =>
        line && line >= 1 && line <= transaction.state.doc.lines
          ? [Decoration.line({ class: className }).range(transaction.state.doc.line(line).from)] : [];
      const ranges = [...mark(move, "executed-line"), ...mark(error, "error-line")];
      if (error && column && error > 0 && error <= transaction.state.doc.lines && column > 0) {
        const row = transaction.state.doc.line(error);
        const chars = [...row.text];
        const index = logicalColumnIndex(chars, error, column);
        const from = row.from + chars.slice(0, index).join("").length;
        if (chars[index]) ranges.push(Decoration.mark({ attributes: { style: "text-decoration:underline wavy #ff937c;text-underline-offset:3px" } }).range(from, from + chars[index].length));
      }
      value = Decoration.set(ranges, true);
    }
    return value;
  },
  provide: field => EditorView.decorations.from(field),
});

export type EditorHandle = { insert(command: Command): void; focusAt(line: number, column: number): void };

export function Editor({ initial, onChange, marks, editorRef, commands, readOnly = false }: {
  initial: string; onChange: (value: string) => void; marks: Marks; editorRef: Ref<EditorHandle>; commands?: Command[]; readOnly?: boolean;
}) {
  const host = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const initialDraft = useRef(initial);
  const editMode = useRef(new Compartment());
  const readonlyMode = (value: boolean) => [EditorState.readOnly.of(value), EditorView.editable.of(!value)];
  const commandRef = useRef(commands);
  commandRef.current = commands;
  const change = useRef(onChange);
  change.current = onChange;

  useEffect(() => {
    const view = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: initialDraft.current,
        extensions: [
          editMode.current.of(readonlyMode(readOnly)), history(), language, syntaxHighlighting(colors), indentUnit.of("    "), lines,
          autocompletion({ override: [ctx => suggestions(ctx, commandRef.current)], defaultKeymap: false,
            activateOnTyping: true, activateOnTypingDelay: 25, interactionDelay: 0, maxRenderedOptions: 12 }),
          EditorView.theme({
            ".cm-tooltip-autocomplete": { backgroundColor: "#15372e", color: "#f2fbf6", borderColor: "#4b7566", maxWidth: "min(92vw, 32rem)" },
            ".cm-tooltip-autocomplete ul li[aria-selected]": { backgroundColor: "#305c4b", color: "white" },
            ".cm-completionDetail": { opacity: "0.8" }
          }),
          lineNumbers(), drawSelection(), highlightActiveLine(),
          EditorView.contentAttributes.of({ "aria-label": "Код алгоритма", spellcheck: "false" }),
          keymap.of([{
            key: "Tab",
            run(editor) {
              if (editor.state.readOnly) return false;
              // Tab принимает именно выбранную подсказку. Если видимый список
              // ещё обновляется, не меняем документ отступом и не закрываем его.
              if (acceptCompletion(editor)) return true;
              return currentCompletions(editor.state).length > 0 || !!editor.dom.querySelector(".cm-tooltip-autocomplete");
            },
          }, ...completionKeymap, {
            key: "Enter",
            run(editor) {
              if (editor.state.readOnly) return false;
              const { from, to } = editor.state.selection.main;
              const line = editor.state.doc.lineAt(from);
              const before = line.text.slice(0, from - line.from);
              let indent = before.match(/^\s*/)?.[0] ?? "";
              const opens = /^(если|иначе|повторить|для каждого)(\s|$)/.test(before.trimStart());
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

  useEffect(() => { viewRef.current?.dispatch({ effects: editMode.current.reconfigure(readonlyMode(readOnly)) }); }, [readOnly]);
  const { error, column, move } = marks;
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const target = error ?? move;
    const effects = [changeMarks.of({ error, column, move }) as StateEffect<unknown>];
    // Подсветка исполняемой строки прокручивает только редактор, не переводит фокус и не изменяет код.
    if (target && target > 0 && target <= view.state.doc.lines) {
      const row = view.state.doc.line(target);
      effects.push(EditorView.scrollIntoView(row.from, { y: "nearest", yMargin: 20 }));
    }
    view.dispatch({ effects });
  }, [error, column, move]);

  useImperativeHandle(editorRef, () => ({
    insert(command) {
      const view = viewRef.current;
      if (!view || view.state.readOnly) return;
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
      const target = view.state.doc.line(Math.max(1, Math.min(line, view.state.doc.lines)));
      const chars = [...target.text];
      const offset = chars.slice(0, logicalColumnIndex(chars, target.number, column)).join("").length;
      view.dispatch({ selection: { anchor: target.from + offset }, scrollIntoView: true });
      view.focus();
    },
  }), []);

  return <div className="code-host" ref={host} />;
}
