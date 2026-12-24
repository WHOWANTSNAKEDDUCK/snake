import type { Observation, Point } from "./api";

export type ArenaSettings = {grid:boolean;coordinates:boolean;axes:boolean;outline:boolean;mode:"whole"|"dim"|"hidden"};
export const defaultArenaSettings:ArenaSettings={grid:true,coordinates:false,axes:false,outline:true,mode:"dim"};

export function relativePoint(p:Point,view:Observation):Point {
  const x=p.x-view.origin.x, y=p.y-view.origin.y;
  switch(view.direction){
    case "up": return {x,y:-y||0};
    case "right": return {x:y,y:x};
    case "down": return {x:-x||0,y};
    case "left": return {x:-y||0,y:-x||0};
  }
}
export function worldPoint(p:Point,view:Observation):Point {
  const {x,y}=p,o=view.origin;
  switch(view.direction){
    case "up": return {x:o.x+x,y:o.y-y};
    case "right": return {x:o.x+y,y:o.y+x};
    case "down": return {x:o.x-x,y:o.y+y};
    case "left": return {x:o.x-y,y:o.y-x};
  }
}
export function relativeCell(p:Point,view:Observation):string|undefined {
  const r=Math.floor(view.size/2);
  return view.cells[p.y+r]?.[p.x+r];
}
export function cellHint(p:Point,view:Observation) {
  const local=relativePoint(p,view), cell=relativeCell(local,view);
  return cell===undefined ? {accessible:false as const} : {accessible:true as const,local,cell,expression:"клетка("+local.x+", "+local.y+") = "+cell};
}
export function matrixRows(view:Observation) {
  const r=Math.floor(view.size/2);
  return Array.from({length:view.size},(_,i)=>({y:r-i,cells:Array.from({length:view.size},(_,j)=>({x:j-r,type:relativeCell({x:j-r,y:r-i},view)}))}));
}
export const pointKey=(p:Point)=>p.x+","+p.y;

// Матрица текущего поля никогда не подменяется снимком предыдущего решения.
export function visionSnapshot(current: Observation | null | undefined, previous: Observation | null | undefined,
  boardTick: number, before: boolean, alive = true) {
  if (before && previous && previous.tick <= boardTick) return { observation: previous, phase: "before" as const };
  return { observation: alive && current?.tick === boardTick ? current : null, phase: "current" as const };
}
