// Общая отрисовка поля для тренировок и трансляции соревнования.

import { useLayoutEffect, useRef } from "react";
import type { Board, Point, Session } from "./api";

type Props = { board: Board; goal: Point | null; duration: number; effect: Session["effect"]; runId: string; projector?: boolean };
const directions = { up: [0, -1], right: [1, 0], down: [0, 1], left: [-1, 0] };
const palette = [["#25935b", "#166744"], ["#5271c8", "#355098"], ["#ad649d", "#82396f"], ["#b08037", "#795520"], ["#c95759", "#923738"], ["#248c98", "#19647a"], ["#7959aa", "#542e85"], ["#597131", "#394d1d"]];
function snakePalette(index: number) {
  if (index < palette.length) return palette[index];
  const hue = (index * 137.508) % 360;
  return [`hsl(${hue} 66% ${index % 2 ? 40 : 47}%)`, `hsl(${hue} 64% 32%)`];
}
export const colorForSnake = (index: number) => snakePalette(index)[0];

export function ArenaCanvas({ board, goal, duration, effect, runId, projector = false }: Props) {
  const ref = useRef<HTMLCanvasElement>(null);
  const previous = useRef<{ board: Board; runId: string } | null>(null);
  const fallen = useRef(new Map<number, number>());

  useLayoutEffect(() => {
    const canvas = ref.current!;
    const context = canvas.getContext("2d");
    if (!context) return;
    const ctx = context;
    const last = previous.current;
    previous.current = { board, runId };
    const sameRun=last?.runId===runId;
    const animate = sameRun && board.tick > last.board.tick && board.tick - last.board.tick <= 3
      && !matchMedia("(prefers-reduced-motion: reduce)").matches;
    const began = performance.now();
    if (!sameRun) fallen.current.clear();
    if (projector) for (const snake of board.snakes) {
      if (snake.alive) fallen.current.delete(snake.id);
      if (!snake.alive && !fallen.current.has(snake.id)) fallen.current.set(snake.id, began);
    }
    let frame = 0;
    const render = (now: number) => {
      const { width } = canvas.getBoundingClientRect();
      if (!width) return;
      const ratio = window.devicePixelRatio || 1;
      const w = Math.round(width * ratio);
      const h = Math.round(w * board.height / board.width);
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      // Переводим координаты клеток в пиксели с учётом плотности экрана.
      const unit = w / board.width;
      const progress = animate ? Math.min(1, (now - began) / Math.max(1, duration)) : 1;
      const ease = 1 - (1 - progress) ** 2;
      let fading = false;
      ctx.setTransform(unit, 0, 0, unit, 0, 0);
      ctx.clearRect(0, 0, board.width, board.height);
      for (let y = 0; y < board.height; y++) {
        for (let x = 0; x < board.width; x++) {
          ctx.fillStyle = (x + y) % 2 ? "#f0f5eb" : "#f7faf3";
          ctx.fillRect(x, y, 1, 1);
        }
      }
      ctx.strokeStyle = "#dfe8d9";
      ctx.lineWidth = 0.021;
      ctx.beginPath();
      for (let x = 1; x < board.width; x++) { ctx.moveTo(x, 0); ctx.lineTo(x, board.height); }
      for (let y = 1; y < board.height; y++) { ctx.moveTo(0, y); ctx.lineTo(board.width, y); }
      ctx.stroke();
      if (goal) {
        ctx.fillStyle = "#dbeed9";
        rounded(ctx, goal.x + .08, goal.y + .08, .84, .84, .17);
        ctx.strokeStyle = "#439a65";
        ctx.lineWidth = .045;
        ctx.setLineDash([.09, .065]);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.beginPath();
        ctx.arc(goal.x + .5, goal.y + .5, .15, 0, Math.PI * 2);
        ctx.stroke();
      }
      for (const cell of board.obstacles) {
        ctx.fillStyle = "#77867b";
        rounded(ctx, cell.x + .09, cell.y + .09, .82, .82, .13);
        ctx.fillStyle = "#a8b4a9";
        rounded(ctx, cell.x + .19, cell.y + .18, .62, .14, .06);
      }
      for (const food of board.food) {
        dot(ctx, food.x + .5, food.y + .53, .24, "#e65b65");
        dot(ctx, food.x + .42, food.y + .46, .06, "#ffadb2");
        ctx.fillStyle = "#308252";
        ctx.beginPath();
        ctx.ellipse(food.x + .57, food.y + .28, .13, .055, -.6, 0, Math.PI * 2);
        ctx.fill();
      }
      for (const [index, snake] of board.snakes.entries()) {
        const death = fallen.current.get(snake.id);
        const opacity = snake.retained ? .55 : death === undefined ? 1 : animate ? Math.max(0, 1 - (now - death) / 420) : 0;
        if (opacity === 0) continue;
        if (opacity < 1) fading = true;
        ctx.globalAlpha=opacity;
        const old = animate && last?.board.snakes[index]?.respawns === snake.respawns ? last?.board.snakes[index]?.segments : undefined;
        // Интерполируем положения сегментов между двумя полученными снимками поля.
        const points = snake.segments.map((point, i) => {
          const from = old?.[i] ?? old?.at(-1) ?? point;
          return { x: from.x + (point.x - from.x) * ease + .5, y: from.y + (point.y - from.y) * ease + .5 };
        });
        const head = points[0];
        if (!head) continue;
        const [dx, dy] = directions[snake.direction];
        ctx.lineJoin = "round";
        ctx.lineCap = "round";
        const [bodyColor, headColor] = snakePalette(snake.id - 1);
        ctx.strokeStyle = snake.alive ? bodyColor : "#849288";
        ctx.lineWidth = .53;
        ctx.beginPath();
        ctx.moveTo(head.x, head.y);
        for (const point of points.slice(1)) ctx.lineTo(point.x, point.y);
        ctx.stroke();
        dot(ctx, head.x, head.y, .35, snake.alive ? headColor : "#65766a");
        for (const side of [-1, 1]) {
          const x = head.x + dx * .14 - dy * side * .14;
          const y = head.y + dy * .14 + dx * side * .14;
          dot(ctx, x, y, .069, "#f7fff1");
          dot(ctx, x + dx * .018, y + dy * .018, .031, "#123725");
        }
        if (projector && board.snakes.length > 8) {
          ctx.fillStyle="#132a20";ctx.font="bold .26px Segoe UI";ctx.textAlign="center";ctx.textBaseline="bottom";
          ctx.strokeStyle="#f7faf3";ctx.lineWidth=.07;ctx.strokeText(String(snake.id),head.x,head.y-.35);
          ctx.fillText(String(snake.id),head.x,head.y-.35);
        }
        const reaction = effect ?? ((last?.board.snakes[index]?.respawns ?? 0) < (snake.respawns ?? 0) ? "respawn" : last?.board.snakes[index]?.alive && !snake.alive ? "collision"
          : (last?.board.snakes[index]?.food_eaten ?? snake.food_eaten) < snake.food_eaten ? "food" : null);
        if (animate && reaction && progress < 1) {
          ctx.globalAlpha = 1 - progress;
          ctx.strokeStyle = reaction === "food" ? "#3aab66" : reaction === "respawn" ? "#438fc1" : "#d9625a";
          ctx.lineWidth = .07;
          ctx.beginPath();
          ctx.arc(head.x, head.y, .35 + progress * .65, 0, Math.PI * 2);
          ctx.stroke();
          ctx.globalAlpha = 1;
        }
        ctx.globalAlpha=1;
      }
      if (progress < 1 || fading) frame = requestAnimationFrame(render);
    };
    const redraw = () => { cancelAnimationFrame(frame); frame = requestAnimationFrame(render); };
    const resize = new ResizeObserver(redraw);
    resize.observe(canvas);
    redraw();
    return () => { resize.disconnect(); cancelAnimationFrame(frame); };
  }, [board, goal, runId, effect, duration, projector]);

  return <canvas ref={ref} style={{ aspectRatio: board.width + " / " + board.height }} role="img"
    aria-label={`Игровое поле ${board.width} на ${board.height}, шаг ${board.tick}`} />;
}

function dot(ctx: CanvasRenderingContext2D, x: number, y: number, radius: number, fill: string) {
  ctx.fillStyle = fill;
  ctx.beginPath();
  ctx.arc(x, y, radius, 0, Math.PI * 2);
  ctx.fill();
}

function rounded(ctx: CanvasRenderingContext2D, x: number, y: number, width: number, height: number, radius: number) {
  ctx.beginPath();
  ctx.roundRect(x, y, width, height, radius);
  ctx.fill();
}
