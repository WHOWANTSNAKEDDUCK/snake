// Общая отрисовка поля для тренировок и трансляции соревнования.

import { useLayoutEffect, useRef, useState } from "react";
import {sampleSnake, updateMotion, type MotionFrame} from "./snakeMotion";
import type { Board, Point, Session, Observation } from "./api";
import {cellHint,relativePoint,worldPoint,defaultArenaSettings,type ArenaSettings} from "./visionCoordinates";
import "./debug-vision.css";

type Props = { board: Board; goal: Point | null; duration: number; effect: Session["effect"]; runId: string; projector?: boolean; observation?: Observation | null; dim?: boolean; onCell?: (point:Point | null) => void; settings?: ArenaSettings; highlight?: Point[]; selectedSnakeId?: number };
const palette = [["#25935b", "#166744"], ["#5271c8", "#355098"], ["#ad649d", "#82396f"], ["#b08037", "#795520"], ["#c95759", "#923738"], ["#248c98", "#19647a"], ["#7959aa", "#542e85"], ["#597131", "#394d1d"]];
function snakePalette(index: number) {
  if (index < palette.length) return palette[index];
  const hue = (index * 137.508) % 360;
  return [`hsl(${hue} 66% ${index % 2 ? 40 : 47}%)`, `hsl(${hue} 64% 32%)`];
}
export const colorForSnake = (index: number) => snakePalette(index)[0];

export function ArenaCanvas({ board, goal, duration, effect, runId, projector = false, observation, dim = false, onCell, settings, highlight, selectedSnakeId }: Props) {
  const ref = useRef<HTMLCanvasElement>(null);
  const motion = useRef<MotionFrame | null>(null);
  const [pointer,setPointer]=useState<{world:Point;left:number;top:number}|null>(null);
  const hint = pointer && (settings || observation) ? observation ? cellHint(pointer.world,observation) : {accessible:false as const} : null;
  const visual = settings ?? {...defaultArenaSettings,mode:dim?"dim":"whole",outline:Boolean(observation)};
  const interactive = Boolean(!projector && (settings || observation || onCell));

  useLayoutEffect(() => {
    const canvas = ref.current!;
    const context = canvas.getContext("2d");
    if (!context) return;
    const ctx = context;
    const playback = motion.current = updateMotion(
      motion.current, board, runId, performance.now(), duration,
      matchMedia("(prefers-reduced-motion: reduce)").matches,
    );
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
      let animating = false;
      ctx.setTransform(unit, 0, 0, unit, 0, 0);
      ctx.clearRect(0, 0, board.width, board.height);
      for (let y = 0; y < board.height; y++) {
        for (let x = 0; x < board.width; x++) {
          ctx.fillStyle = visual.grid && (x + y) % 2 ? "#f0f5eb" : "#f7faf3";
          ctx.fillRect(x, y, 1, 1);
        }
      }
      if (visual.grid) {
      ctx.strokeStyle = "#dfe8d9";
      ctx.lineWidth = 0.021;
      ctx.beginPath();
      for (let x = 1; x < board.width; x++) { ctx.moveTo(x, 0); ctx.lineTo(x, board.height); }
      for (let y = 1; y < board.height; y++) { ctx.moveTo(0, y); ctx.lineTo(board.width, y); }
      ctx.stroke();
      }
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
      let selectedHead: Point | undefined;
      for (const snake of board.snakes) {
        const sampled = sampleSnake(playback,snake,now);
        animating ||= sampled.moving;
        const points = sampled.points.map(point => ({x:point.x+.5,y:point.y+.5}));
        const head = points[0];
        if (!head) continue;
        if (!projector && snake.alive && snake.id === selectedSnakeId) selectedHead=head;
        ctx.globalAlpha = snake.retained ? .55 : 1;
        const [dx,dy] = sampled.heading;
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
        if (snake.alive) for (const side of [-1, 1]) {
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
        ctx.globalAlpha=1;
      }
      for (const reaction of playback.reactions.values()) {
        const progress = Math.max(0,(now-reaction.began)/240);
        if (progress >= 1) continue;
        animating = true;
        ctx.globalAlpha = 1-progress;
        ctx.strokeStyle = reaction.kind === "food" ? "#3aab66" : reaction.kind === "respawn" ? "#438fc1" : "#d9625a";
        ctx.lineWidth=.07;
        ctx.beginPath();
        ctx.arc(reaction.position.x+.5,reaction.position.y+.5,.35+progress*.65,0,Math.PI*2);
        ctx.stroke();
        ctx.globalAlpha=1;
      }
      if (observation) {
        const {origin,size} = observation, radius = (size - 1) / 2;
        const x = Math.max(0,origin.x-radius), y = Math.max(0,origin.y-radius);
        const right = Math.min(board.width,origin.x+radius+1), bottom = Math.min(board.height,origin.y+radius+1);
        if (visual.mode !== "whole") {
          ctx.fillStyle = visual.mode==="hidden"?"#dce4db":"rgba(17,34,32,.48)";
          ctx.fillRect(0,0,board.width,y); ctx.fillRect(0,bottom,board.width,board.height-bottom);
          ctx.fillRect(0,y,x,bottom-y); ctx.fillRect(right,y,board.width-right,bottom-y);
        }
        if (visual.coordinates || visual.axes || highlight?.length) {
          ctx.save();ctx.beginPath();ctx.rect(x,y,right-x,bottom-y);ctx.clip();
          if(visual.axes){
            const axis = (start:Point,end:Point,label:string,color:string) => {
              const a=worldPoint(start,observation),b=worldPoint(end,observation);
              ctx.strokeStyle=color;ctx.lineWidth=.06;ctx.setLineDash([.18,.09]);ctx.beginPath();ctx.moveTo(a.x+.5,a.y+.5);ctx.lineTo(b.x+.5,b.y+.5);ctx.stroke();ctx.setLineDash([]);
              // Find the last positive cell that is actually on the board.
              for(let d=radius;d>=0;d--){
                const q=worldPoint(label==="X"?{x:d,y:0}:{x:0,y:d},observation);
                if(q.x<x||q.x>=right||q.y<y||q.y>=bottom)continue;
                ctx.font="bold "+Math.min(1.05,Math.max(.28,9/(unit/ratio)))+"px Segoe UI";ctx.fillStyle=color;ctx.textAlign="center";ctx.textBaseline="bottom";
                ctx.strokeStyle="#f7faf3";ctx.lineWidth=Math.max(.06,1.5/(unit/ratio));ctx.strokeText("+"+label,q.x+.5,q.y+.7);ctx.fillText("+"+label,q.x+.5,q.y+.7);break;
              }
            };
            axis({x:-radius,y:0},{x:radius,y:0},"X","#925721");
            axis({x:0,y:-radius},{x:0,y:radius},"Y","#0c665d");
          }
          if(visual.coordinates){
            const cssUnit=unit/ratio, stride=Math.max(1,Math.ceil(28/cssUnit));
            const font=Math.min(1.1,Math.max(.22,9/cssUnit));
            ctx.font=font+"px Segoe UI";ctx.textAlign="center";ctx.textBaseline="top";
            for(let yy=y;yy<bottom;yy++)for(let xx=x;xx<right;xx++){
              const r=relativePoint({x:xx,y:yy},observation);
              if(r.x%stride!==0||r.y%stride!==0)continue;
              const label=r.x+","+r.y;
              ctx.strokeStyle="#f7faf3";ctx.lineWidth=Math.max(.045,1.5/cssUnit);ctx.strokeText(label,xx+.5,yy+.065);
              ctx.fillStyle="#214c36";ctx.fillText(label,xx+.5,yy+.065);
            }
          }
          for(const cell of highlight??[]){
            if(Math.abs(cell.x)>radius||Math.abs(cell.y)>radius)continue;
            const p=worldPoint(cell,observation);ctx.strokeStyle="#edb34b";ctx.lineWidth=.09;ctx.strokeRect(p.x+.05,p.y+.05,.9,.9);
          }
          ctx.restore();
        }
        if(visual.outline){
          ctx.strokeStyle = "#00796b"; ctx.lineWidth = .075;
          ctx.setLineDash([.2,.12]); ctx.strokeRect(x+.04,y+.04,right-x-.08,bottom-y-.08); ctx.setLineDash([]);
        }
      } else if(settings && visual.mode!=="whole"){
        ctx.fillStyle=visual.mode==="hidden"?"#dce4db":"rgba(17,34,32,.48)";
        ctx.fillRect(0,0,board.width,board.height);
      }
      // Selection is a presentation overlay. It cannot change motion tracks or snapshot data.
      if (selectedHead && (visual.mode!=="hidden" || observation && Math.abs(selectedHead.x-observation.origin.x-.5)<=observation.size/2 && Math.abs(selectedHead.y-observation.origin.y-.5)<=observation.size/2)) {
        ctx.save();
        ctx.beginPath();ctx.arc(selectedHead.x,selectedHead.y,.43,0,Math.PI*2);
        ctx.strokeStyle="#fff";ctx.lineWidth=.10;ctx.stroke();
        ctx.strokeStyle="#184837";ctx.lineWidth=.047;ctx.stroke();
        ctx.restore();
      }
      if (animating) frame = requestAnimationFrame(render);
    };
    const redraw = () => { cancelAnimationFrame(frame); frame = requestAnimationFrame(render); };
    const resize = new ResizeObserver(redraw);
    resize.observe(canvas);
    redraw();
    return () => { resize.disconnect(); cancelAnimationFrame(frame); };
  }, [board, goal, runId, effect, duration, projector, observation, dim, settings, highlight, selectedSnakeId]);

  const surface=<canvas onPointerMove={interactive ? event => {
    const rect=event.currentTarget.getBoundingClientRect();
    const left=(event.clientX-rect.left)/rect.width, top=(event.clientY-rect.top)/rect.height;
    const world={x:Math.min(board.width-1,Math.max(0,Math.floor(left*board.width))),y:Math.min(board.height-1,Math.max(0,Math.floor(top*board.height)))};
    setPointer({world,left,top});onCell?.(world);
  }:undefined} onPointerLeave={interactive?()=>{setPointer(null);onCell?.(null);}:undefined} ref={ref}
    style={{ aspectRatio: board.width + " / " + board.height }} role="img"
    aria-label={`Игровое поле ${board.width} на ${board.height}, шаг ${board.tick}${selectedSnakeId!==undefined&&!projector?", выбрана змейка №"+selectedSnakeId:""}`} />;
  if(!interactive)return surface;
  return <div className="vision-canvas">
    {surface}
    {pointer && hint && <div role="tooltip" className={"arena-cell-tooltip"+(pointer.top>.66?" above":"")}
      style={{left:`clamp(min(112px, 50%), ${pointer.left*100}%, max(calc(100% - 112px), 50%))`,top:(pointer.top*100)+"%"}}>
      {hint.accessible?<><strong>Координаты ({hint.local.x}, {hint.local.y})</strong><span>Содержимое — {hint.cell}</span><code>{hint.expression}</code></>:<span>Клетка недоступна алгоритму</span>}
    </div>}
  </div>;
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
