import { useLayoutEffect, useRef } from "react";
import type { Board, Point, Session } from "./api";

type Props = { board: Board; goal: Point | null; duration: number; effect: Session["effect"]; runId: string };
const directions = { up: [0, -1], right: [1, 0], down: [0, 1], left: [-1, 0] };
const palette = [["#25935b", "#166744"], ["#5271c8", "#355098"], ["#ad649d", "#82396f"], ["#b08037", "#795520"]];

export function ArenaCanvas({ board, goal, duration, effect, runId }: Props) {
  const ref = useRef<HTMLCanvasElement>(null);
  const previous = useRef<{ board: Board; runId: string } | null>(null);

  useLayoutEffect(() => {
    const canvas = ref.current!;
    const context = canvas.getContext("2d");
    if (!context) return;
    const ctx = context;
    const last = previous.current;
    previous.current = { board, runId };
    const animate = last?.runId === runId && last.board.tick + 1 === board.tick
      && !matchMedia("(prefers-reduced-motion: reduce)").matches;
    const began = performance.now();
    let frame = 0;
    const render = (now: number) => {
      const { width } = canvas.getBoundingClientRect();
      if (!width) return;
      const ratio = window.devicePixelRatio || 1;
      const w = Math.round(width * ratio);
      const h = Math.round(w * board.height / board.width);
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      const unit = w / board.width;
      const progress = animate ? Math.min(1, (now - began) / Math.max(1, duration)) : 1;
      const ease = 1 - (1 - progress) ** 2;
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
        const old = animate ? last?.board.snakes[index]?.segments : undefined;
        const points = snake.segments.map((point, i) => {
          const from = old?.[i] ?? old?.at(-1) ?? point;
          return { x: from.x + (point.x - from.x) * ease + .5, y: from.y + (point.y - from.y) * ease + .5 };
        });
        const head = points[0];
        if (!head) continue;
        const [dx, dy] = directions[snake.direction];
        ctx.lineJoin = "round";
        ctx.lineCap = "round";
        const [bodyColor, headColor] = palette[index % palette.length];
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
        if (animate && effect && progress < 1) {
          ctx.globalAlpha = 1 - progress;
          ctx.strokeStyle = effect === "food" ? "#3aab66" : "#d9625a";
          ctx.lineWidth = .07;
          ctx.beginPath();
          ctx.arc(head.x, head.y, .35 + progress * .65, 0, Math.PI * 2);
          ctx.stroke();
          ctx.globalAlpha = 1;
        }
      }
      if (progress < 1) frame = requestAnimationFrame(render);
    };
    const redraw = () => { cancelAnimationFrame(frame); frame = requestAnimationFrame(render); };
    const resize = new ResizeObserver(redraw);
    resize.observe(canvas);
    redraw();
    return () => { resize.disconnect(); cancelAnimationFrame(frame); };
  }, [board, goal, runId, effect, duration]);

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
