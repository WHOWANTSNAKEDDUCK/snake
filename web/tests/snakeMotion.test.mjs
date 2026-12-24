import test from "node:test";
import assert from "node:assert/strict";
import {updateMotion,sampleSnake} from "../src/snakeMotion.ts";
const p=(x,y)=>({x,y});
const snake=(id,segments,fields={})=>({id,name:"s"+id,segments,direction:"right",score:0,food_eaten:0,alive:true,...fields});
const board=(tick,...snakes)=>({width:20,height:20,tick,obstacles:[],food:[],snakes});
const render=(frame,id,t)=>sampleSnake(frame,frame.board.snakes.find(s=>s.id===id),t);
const step=(frame,b,time=0,duration=200,run="1",reduced=false)=>updateMotion(frame,b,run,time,duration,reduced);
const start=()=>step(null,board(0,snake(1,[p(2,2),p(1,2),p(0,2)])));
const straight=()=>step(start(),board(1,snake(1,[p(3,2),p(2,2),p(1,2)])),100);
test("linear progress over entire tick and exact final state",()=>{
 const f=straight(), halfway=render(f,1,200);
 assert.deepEqual(halfway.points,[p(2.5,2),p(2,2),p(1,2),p(.5,2)]);
 assert.equal(render(f,1,299).moving,true);
 assert.deepEqual(render(f,1,300).points,f.board.snakes[0].segments);
 assert.equal(render(f,1,300).moving,false);
});
test("90-degree corner preserves the route and never cuts diagonally",()=>{
 const f=step(start(),board(1,snake(1,[p(2,3),p(2,2),p(1,2)],{direction:"down"})),100);
 assert.deepEqual(render(f,1,200).points,[p(2,2.5),p(2,2),p(1,2),p(.5,2)]);
 assert.deepEqual(render(f,1,200).heading,[0,1]);
 assert.deepEqual(render(f,1,300).points,[p(2,3),p(2,2),p(1,2)]);
});
test("growth holds the tail and extends the travelled path",()=>{
 const f=step(start(),board(1,snake(1,[p(3,2),p(2,2),p(1,2),p(0,2)],{food_eaten:1})),100);
 assert.deepEqual(render(f,1,200).points,[p(2.5,2),p(2,2),p(1,2),p(0,2)]);
 assert.equal(f.reactions.get(1).kind,"food");
});
test("early turn continues from the actual displayed head and tail",()=>{
 const f=straight(), g=step(f,board(2,snake(1,[p(3,3),p(3,2),p(2,2)],{direction:"down"})),200);
 assert.deepEqual(render(g,1,200).points,render(f,1,200).points);
 assert.deepEqual(render(g,1,300).points,[p(3,2.25),p(3,2),p(2,2),p(1.25,2)]);
 assert.deepEqual(render(g,1,400).points,g.board.snakes[0].segments);
});
test("same-tick UI/network refresh doesn't interrupt playback; speed rescales remaining interval once",()=>{
 const f=straight(), repeat=step(f,structuredClone(f.board),180);
 assert.deepEqual(render(repeat,1,200),render(f,1,200));
 const faster=step(repeat,repeat.board,200,100);
 assert.deepEqual(render(faster,1,200),render(f,1,200));
 const another=step(faster,structuredClone(faster.board),210,100);
 assert.equal(render(another,1,249).moving,true);
 assert.equal(render(another,1,250).moving,false);
});
test("death drops nonretained body immediately; retained bodies stay at actual coordinates",()=>{
 const f=straight(), dead=snake(1,[p(3,2),p(2,2),p(1,2)],{alive:false});
 const gone=step(f,board(2,dead),200);
 assert.equal(render(gone,1,200).points.length,0);
 assert.equal(gone.reactions.get(1).kind,"collision");
 const obstacle=step(f,board(2,{...dead,retained:true}),200);
 assert.deepEqual(render(obstacle,1,200).points,dead.segments);
 const respawn=step(gone,board(3,snake(1,[p(9,8),p(8,8),p(7,8)],{respawns:1})),300);
 assert.equal(render(respawn,1,301).moving,false);
 assert.deepEqual(render(respawn,1,301).points,respawn.board.snakes[0].segments);
});
test("missing tick, rewind, restart, reduced motion and changed map snap to authoritative board",()=>{
 const f=straight(), next=board(2,snake(1,[p(4,2),p(3,2),p(2,2)]));
 for(const g of [step(f,{...next,tick:5},200),step(f,{...next,tick:0},200),step(f,next,200,100,"2"),step(f,next,200,100,"1",true),step(f,{...next,width:30},200)]){
    assert.deepEqual(render(g,1,200).points,g.board.snakes[0].segments);
    assert.equal(render(g,1,200).moving,false);
 }
});
test("physical identities not list indices govern matching, with absent snakes dropped",()=>{
 const f=step(null,board(0,snake(2,[p(6,5),p(5,5)]),snake(1,[p(2,2),p(1,2)])));
 const g=step(f,board(1,snake(1,[p(3,2),p(2,2)])),100);
 assert.deepEqual(render(g,1,100).points,f.board.snakes[1].segments);
 assert.equal(g.tracks.has(2),false);
});

test("switching visual focus in an unchanged demo snapshot retains every snake's motion",()=>{
 const f=step(null,board(0,snake(1,[p(2,2),p(1,2)]),snake(2,[p(6,5),p(7,5)],{direction:"left"})));
 const g=step(f,board(1,snake(1,[p(3,2),p(2,2)]),snake(2,[p(5,5),p(6,5)],{direction:"left"})),100);
 const focusRefresh=step(g,structuredClone(g.board),150);
 for(const id of [1,2]) assert.deepEqual(render(focusRefresh,id,175),render(g,id,175));
});
