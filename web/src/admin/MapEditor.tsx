// Визуальный конструктор препятствий, еды, стартовых ячеек и цели.

import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent } from "react";
import { Eraser, Flag, Redo2, Undo2, WandSparkles } from "lucide-react";
import type { Point } from "../api";
import { body, headingLabels, headingVectors, inside, key, placeStarts, resizeMap, type Draft, type Heading } from "./model";

type Tool = "wall" | "food" | "start" | "goal" | "erase";
type Grid = Pick<Draft, "width" | "height" | "obstacles" | "food" | "starts" | "objective">;
const grid = ({ width, height, obstacles, food, starts, objective }: Draft): Grid => ({ width, height, obstacles, food, starts, objective });
const tools: { id: Tool; title: string }[] = [
  { id: "wall", title: "Препятствие" }, { id: "food", title: "Еда" },
  { id: "start", title: "Старт" }, { id: "goal", title: "Цель" }, { id: "erase", title: "Ластик" },
];

export function MapEditor({ draft, change }: { draft: Draft; change: (data: Partial<Draft>) => void }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const stroke = useRef<{ before: Grid; next: Draft; previous: Point } | null>(null);
  const [tool, setTool] = useState<Tool>("wall");
  const [direction, setDirection] = useState<Heading>("right");
  const [slot, setSlot] = useState(-1);
  const [cursor, setCursor] = useState<Point | null>(null);
  const [past, setPast] = useState<Grid[]>([]);
  const [future, setFuture] = useState<Grid[]>([]);
  const [message, setMessage] = useState("");
  useEffect(() => {
    if ((tool === "goal" && draft.competition)) setTool("wall");
  }, [draft.competition, tool]);
  useEffect(() => {
    if (slot >= draft.starts.length) setSlot(-1);
  }, [draft.starts.length, slot]);

  function remember(before: Grid) { setPast(list => [...list.slice(-39), before]); setFuture([]); setMessage(""); }
  function commit(data: Partial<Grid>) { remember(grid(draft)); change(data); }
  function undo() {
    const previous = past.at(-1);
    if (!previous) return;
    setPast(past.slice(0, -1)); setFuture([...future, grid(draft)]); change(previous); setMessage("");
  }
  function redo() {
    const next = future.at(-1);
    if (!next) return;
    setFuture(future.slice(0, -1)); setPast([...past, grid(draft)]); change(next); setMessage("");
  }
  const currentSize = resizeMap(draft, draft.width, draft.height);
  function resize(width: number, height: number) {
    if (width === draft.width && height === draft.height) return true;
    const outcome = resizeMap(draft, width, height);
    if (outcome.issue) { setMessage(outcome.issue); return false; }
    commit({ width, height });
    setCursor(null);
    return true;
  }
  function autoStarts() {
    const starts = placeStarts(draft);
    if (!starts.length) setMessage("Не удалось расставить старты. Освободи клетки или увеличь карту.");
    else { setSlot(-1); commit({ starts }); }
  }
  function dimension(field: "width" | "height", label: string) {
    return <label>{label}<input key={draft[field]} type="number" min={4} max={40} step={1} defaultValue={draft[field]}
      onKeyDown={event => {
        if (event.key === "Enter") event.currentTarget.blur();
      }} onBlur={event => {
        const value = event.currentTarget.valueAsNumber;
        const valid = resize(field === "width" ? value : draft.width, field === "height" ? value : draft.height);
        if (!valid) event.currentTarget.value = String(draft[field]);
      }} /></label>;
  }
  function point(event: PointerEvent<HTMLCanvasElement>): Point {
    const bounds = event.currentTarget.getBoundingClientRect();
    return { x: Math.floor((event.clientX - bounds.left) * draft.width / bounds.width),
      y: Math.floor((event.clientY - bounds.top) * draft.height / bounds.height) };
  }
  function paint(current: Draft, cell: Point): Draft {
    if ((tool === "goal" && current.competition)) return current;
    const same = (other: Point) => key(other) === key(cell);
    if (tool === "start") {
      const index = current.starts[slot] ? slot : current.starts.findIndex(start => same(start.cell));
      if (index < 0 && current.starts.length >= current.players) {
        setMessage("Выбери номер старта для замены или увеличь число участников."); return current;
      }
      const starts = [...current.starts];
      starts[index < 0 ? starts.length : index] = { cell, direction };
      return { ...current, starts };
    }
    if (tool === "goal") return { ...current, objective: { kind: "reach", cell } };
    if (tool === "erase") return {
      ...current, obstacles: current.obstacles.filter(p => !same(p)), food: current.food.filter(p => !same(p)),
      starts: current.starts.filter(start => !body(start, current.length).some(same)),
      objective: current.objective.kind === "reach" && current.objective.cell && same(current.objective.cell)
        ? { kind: "reach", cell: null } : current.objective,
    };
    const field = tool === "wall" ? "obstacles" : "food";
    if (current[field].some(same)) return current;
    return { ...current, [field]: [...current[field], cell] };
  }

  function down(event: PointerEvent<HTMLCanvasElement>) {
    if (event.button !== 0) return;
    const cell = point(event);
    if (!inside(draft, cell)) return;
    setMessage("");
    const next = paint(draft, cell);
    if (tool === "start" || tool === "goal") { if (next !== draft) commit(grid(next)); return; }
    event.currentTarget.setPointerCapture(event.pointerId);
    stroke.current = { before: grid(draft), next, previous: cell };
    change(grid(next));
  }
  function move(event: PointerEvent<HTMLCanvasElement>) {
    const cell = point(event);
    setCursor(inside(draft, cell) ? cell : null);
    const active = stroke.current;
    if (!active || !inside(draft, cell)) return;
    const dx = cell.x - active.previous.x;
    const dy = cell.y - active.previous.y;
    const distance = Math.max(Math.abs(dx), Math.abs(dy));
    for (let i = 1; i <= distance; i++) {
      active.next = paint(active.next, { x: Math.round(active.previous.x + dx * i / distance), y: Math.round(active.previous.y + dy * i / distance) });
    }
    active.previous = cell;
    change(grid(active.next));
  }
  function end() { if (stroke.current) remember(stroke.current.before); stroke.current = null; }

  useLayoutEffect(() => {
    const element = canvas.current!;
    const draw = () => {
      const context = element.getContext("2d");
      if (!context) return;
      const scale = devicePixelRatio || 1;
      const width = Math.round(element.clientWidth * scale);
      if (!width) return;
      element.width = width;
      element.height = Math.round(width * draft.height / draft.width);
      const unit = width / draft.width;
      context.setTransform(unit, 0, 0, unit, 0, 0);
      for (let y = 0; y < draft.height; y++) for (let x = 0; x < draft.width; x++) {
        context.fillStyle = (x + y) % 2 ? "#eef4e9" : "#f7faf4";
        context.fillRect(x, y, 1, 1);
        context.strokeStyle = "#d9e3d6"; context.lineWidth = .018; context.strokeRect(x, y, 1, 1);
      }
      const dot = (p: Point, color: string, radius: number) => {
        context.fillStyle = color; context.beginPath(); context.arc(p.x + .5, p.y + .5, radius, 0, Math.PI * 2); context.fill();
      };
      for (const p of draft.obstacles) { context.fillStyle = "#77867b"; context.fillRect(p.x + .08, p.y + .08, .84, .84); }
      for (const p of draft.food) dot(p, "#d9505e", .24);
      if (draft.objective.kind === "reach" && draft.objective.cell) {
        const { x, y } = draft.objective.cell;
        context.strokeStyle = "#237a4d"; context.lineWidth = .06; context.strokeRect(x + .13, y + .13, .74, .74);
        dot({ x, y }, "#94c69a", .23);
      }
      const colors = ["#18784a", "#375aba", "#964681", "#986019"];
      draft.starts.forEach((start, index) => {
        const color = colors[index % colors.length];
        const [dx, dy] = headingVectors[start.direction];
        for (const p of body(start, draft.length).slice(1)) dot(p, color, .29);
        dot(start.cell, color, .4);
        context.fillStyle = "#fff"; context.font = "bold .32px Segoe UI"; context.textAlign = "center"; context.textBaseline = "middle";
        context.fillText(String(index + 1), start.cell.x + .5, start.cell.y + .5);
        context.lineWidth = .11; context.lineCap = "round"; context.strokeStyle = color; context.beginPath();
        context.moveTo(start.cell.x + .5 + dx * .35, start.cell.y + .5 + dy * .35);
        context.lineTo(start.cell.x + .5 + dx * .52, start.cell.y + .5 + dy * .52); context.stroke();
      });
      if (cursor) { context.strokeStyle = "#16804d"; context.lineWidth = .06; context.strokeRect(cursor.x + .04, cursor.y + .04, .92, .92); }
    };
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(element);
    return () => observer.disconnect();
  }, [draft, cursor]);

  function mirror() {
    const flip = ({ x, y }: Point) => ({ x: draft.width - 1 - x, y });
    const reflected = (points: Point[]) => [...new Map(points.flatMap(p => [[key(p), p], [key(flip(p)), flip(p)]] as [string, Point][])).values()];
    const starts = [...draft.starts];
    for (const start of draft.starts) {
      const cell = flip(start.cell);
      if (!starts.some(other => key(other.cell) === key(cell))) {
        const direction = start.direction === "left" ? "right" : start.direction === "right" ? "left" : start.direction;
        starts.push({ cell, direction });
      }
    }
    if (starts.length > draft.players) { setMessage("Увеличь число участников, чтобы добавить зеркальные старты."); return; }
    commit({ obstacles: reflected(draft.obstacles), food: reflected(draft.food), starts });
  }

  return <section className="panel map-panel">
    <div className="panel-heading"><h2>Игровое поле</h2><span className="file-name">{draft.width} × {draft.height} · стартов: {draft.starts.length}/{draft.players}</span></div>
    <div className="map-inner">
      <section className="map-size" aria-label="Размер карты">
        <h3>Размер карты</h3>
        <div className="map-size-presets">
          {[20, 30, 40].map(n => <button type="button" key={n}
            aria-pressed={draft.width === n && draft.height === n} onClick={() => resize(n, n)}>{n}×{n}</button>)}
        </div>
        <div className="map-options">
          {dimension("width", "Ширина")}{dimension("height", "Высота")}
        </div>
        <small>Размер в клетках, от 4 до 40. Можно задать до рисования или изменить позже. Ручная разметка не удаляется автоматически.</small>
        <button type="button" className="size-starts" onClick={autoStarts}><WandSparkles size={16}/> Расставить старты</button>
        {currentSize.startsOutside > 0 && <p className="admin-note size-note" role="status">Стартов за новой границей или без места для первого хода: {currentSize.startsOutside}. Расставь старты заново или отмени изменение размера.</p>}
        {message && <p className="admin-note size-note" role="status">{message}</p>}
      </section>
      <div className="map-tools" aria-label="Инструменты карты">{tools.filter(item => !(draft.competition && item.id === "goal")).map(item =>
        <button type="button" key={item.id} aria-pressed={tool === item.id} onClick={() => setTool(item.id)}>
          {item.id === "goal" ? <Flag size={14} /> : item.id === "erase" ? <Eraser size={14} /> : <i className={"tool-dot " + item.id} />}{item.title}
        </button>)}</div>
      {tool === "start" && <div className="map-options">
        <label>Старт <select value={slot} onChange={event => {
          const index = Number(event.target.value); setSlot(index);
          if (draft.starts[index]) setDirection(draft.starts[index].direction);
        }}><option value={-1}>Новый или по клетке</option>{draft.starts.map((_, i) => <option value={i} key={i}>№{i + 1}</option>)}</select></label>
        <label>Направление <select value={direction} onChange={event => {
          const direction = event.target.value as Heading;
          setDirection(direction);
          if (draft.starts[slot]) commit({ starts: draft.starts.map((start, i) => i === slot ? { ...start, direction } : start) });
        }}>{Object.entries(headingLabels).map(([id, title]) => <option value={id} key={id}>{title}</option>)}</select></label>
      </div>}
      <div className="map-canvas">
        <canvas aria-label="Редактор карты" ref={canvas} style={{ aspectRatio: draft.width + "/" + draft.height }}
          onPointerDown={down} onPointerMove={move} onPointerUp={end} onPointerCancel={end} onLostPointerCapture={end}
          onPointerLeave={() => setCursor(null)} />
      </div>
      {cursor && <span className="map-cursor">x {cursor.x} · y {cursor.y}</span>}
      <div className="map-actions">
        <button type="button" onClick={undo} disabled={!past.length}><Undo2 size={16} /> Отменить</button>
        <button type="button" onClick={redo} disabled={!future.length}><Redo2 size={16} /> Повторить</button>
        <button type="button" onClick={mirror}>Отразить</button>
        <button type="button" onClick={() => {
          if (window.confirm("Очистить карту? Это действие можно отменить.")) {
            setSlot(-1);
            commit({ obstacles: [], food: [], starts: [], objective: draft.objective.kind === "reach" ? { kind: "reach", cell: null } : draft.objective });
          }
        }}>Очистить</button>
      </div>
    </div>
  </section>;
}
