// Draw a continuous centreline along the real grid route. Never infer moves across missing ticks.
import type { Board, Point, Heading } from "./api";

type Snake = Board["snakes"][number];
type Travel = { trail: Point[]; startHead: number; startTail: number; endTail: number; began: number; duration: number; period: number };
export type MotionFrame = {
  runId: string; board: Board; tracks: Map<number,Travel>;
  reactions: Map<number,{kind:"food"|"respawn"|"collision";position:Point;began:number}>;
};
const same = (a:Point,b:Point) => a.x===b.x && a.y===b.y;
const adjacent = (a:Point,b:Point) => Math.abs(a.x-b.x)+Math.abs(a.y-b.y)===1;
const headingVectors:Record<Heading,[number,number]> = {up:[0,-1],right:[1,0],down:[0,1],left:[-1,0]};
const distances = (travel:Travel,now:number) => {
  const progress=Math.max(0,Math.min(1,(now-travel.began)/travel.duration));
  return {head:travel.startHead*(1-progress), tail:travel.startTail+(travel.endTail-travel.startTail)*progress, moving:progress<1};
};
const at = (trail:Point[],distance:number):Point => {
  const i=Math.min(trail.length-1,Math.floor(distance));
  const a=trail[i], b=trail[Math.min(i+1,trail.length-1)];
  const rate=distance-i;
  return {x:a.x+(b.x-a.x)*rate,y:a.y+(b.y-a.y)*rate};
};
function validMove(old:Snake,next:Snake){
  const n=next.segments.length,m=old.segments.length;
  return old.alive&&next.alive&&old.respawns===next.respawns&&n>0&&m>0
    && (n===m || n===m+1) && adjacent(next.segments[0],old.segments[0])
    && next.segments.slice(1).every((p,i)=>same(p,old.segments[i]));
}
function samePose(a:Snake,b:Snake){
  return a.alive===b.alive && a.retained===b.retained && a.respawns===b.respawns
    && a.direction===b.direction && a.segments.length===b.segments.length
    && a.segments.every((p,i)=>same(p,b.segments[i]));
}

export function updateMotion(prev:MotionFrame|null,board:Board,runId:string,now:number,duration:number,reduce=false):MotionFrame{
  const comparable = prev && runId===prev.runId && board.width===prev.board.width && board.height===prev.board.height;
  const prior = new Map(comparable ? prev.board.snakes.map(s=>[s.id,s]) : []);
  const tracks=new Map<number,Travel>();
  const reactions:MotionFrame["reactions"]=new Map();
  if (comparable && board.tick===prev.board.tick && !reduce) {
    // Repeated WebSocket snapshots and UI-only rerenders must not restart animation.
    for(const snake of board.snakes){
      const old=prior.get(snake.id);
      if(!old||!samePose(old,snake))continue;
      const trip=prev.tracks.get(snake.id);
      if (trip && distances(trip,now).moving) {
        const d=distances(trip,now);
        tracks.set(snake.id,trip.period===duration ? trip :
          {...trip,startHead:d.head,startTail:d.tail,began:now,period:duration,duration:Math.max(1,duration*(1-(now-trip.began)/trip.duration))});
      }
      const effect=prev.reactions.get(snake.id);
      if(effect && now-effect.began<240) reactions.set(snake.id,effect);
    }
  } else if (comparable && board.tick===prev.board.tick+1 && !reduce) {
    for(const snake of board.snakes){
      const old=prior.get(snake.id);
      if(!old)continue;
      if(validMove(old,snake)){
        const active=prev.tracks.get(snake.id);
        const d=active && distances(active,now);
        const stillMoving=d?.moving;
        const oldTrail=stillMoving ? active!.trail : old.segments;
        const startHead=1+(stillMoving ? d!.head : 0);
        const startTail=1+(stillMoving ? d!.tail : old.segments.length-1);
        const endTail=snake.segments.length-1;
        const trail=[snake.segments[0],...oldTrail].slice(0,Math.ceil(Math.max(startTail,endTail))+1);
        tracks.set(snake.id,{trail,startHead,startTail,endTail,began:now,period:duration,duration:Math.max(1,duration)});
      }
      const kind=old.alive&&!snake.alive ? "collision" :
        (old.respawns??0)<(snake.respawns??0) ? "respawn" :
        old.food_eaten<snake.food_eaten ? "food" : null;
      const position=kind==="collision" ? snake.segments[0]??old.segments[0] : snake.segments[0];
      if(kind && position) reactions.set(snake.id,{kind,position,began:now});
    }
  }
  // With missing/rewound ticks, changed map/run, or respawn, use authoritative new pose.
  return {runId,board,tracks,reactions};
}

export function sampleSnake(frame:MotionFrame,snake:Snake,now:number) {
  const trip=frame.tracks.get(snake.id);
  if (!snake.alive && !snake.retained) return {points:[],heading:headingVectors[snake.direction],moving:false};
  if (!trip) return {points:snake.segments,heading:headingVectors[snake.direction],moving:false};
  const {head,tail,moving}=distances(trip,now);
  if(!moving) return {points:snake.segments,heading:headingVectors[snake.direction],moving:false};
  // Keep the vertex of each turn, so the body doesn't cut diagonally through walls.
  const points=[at(trip.trail,head)];
  for(let i=Math.floor(head)+1;i<tail;i++)points.push(trip.trail[i]);
  if(tail>head)points.push(at(trip.trail,tail));
  const i=Math.min(trip.trail.length-1,Math.ceil(head));
  const a=trip.trail[i],b=trip.trail[Math.max(0,i-1)];
  const heading:[number,number]=i ? [b.x-a.x,b.y-a.y] : headingVectors[snake.direction];
  return {points,heading,moving};
}
