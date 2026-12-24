import test from "node:test";
import assert from "node:assert/strict";
import {relativePoint,worldPoint,relativeCell,cellHint,matrixRows,visionSnapshot} from "../src/visionCoordinates.ts";
const o=(direction)=>({size:3,direction,origin:{x:10,y:15},tick:7,cells:[["стена","тело_свое","свободно"],["голова_соперника","своя_голова","тело_соперника"],["свободно","яблоко","стена"]],food:[{x:0,y:1}],opponents:[],own_body:[{x:0,y:-1}]});
test("all four headings transform right and forward exactly and invert",()=>{
 const examples={up:{x:12,y:12},right:{x:13,y:17},down:{x:8,y:18},left:{x:7,y:13}};
 for(const [direction,example] of Object.entries(examples)){
    assert.deepEqual(worldPoint({x:2,y:3},o(direction)),example);
    assert.deepEqual(relativePoint(example,o(direction)),{x:2,y:3});
    assert.deepEqual(relativePoint(worldPoint({x:-2,y:-3},o(direction)),o(direction)),{x:-2,y:-3});
 }
});
test("render reordered y only; center and positive x/y correspond to real observation",()=>{
 const rows=matrixRows(o("right"));
 assert.deepEqual(rows.map(row=>row.y),[1,0,-1]);
 assert.deepEqual(rows[1].cells.map(cell=>cell.x),[-1,0,1]);
 assert.equal(rows[1].cells[1].type,"своя_голова");
 assert.equal(rows[0].cells[1].type,"яблоко");
 assert.equal(rows[1].cells[2].type,"тело_соперника");
 assert.equal(rows[2].cells[1].type,"тело_свое");
});
test("hover gives real DSL and no coordinates or content outside view",()=>{
 const obs=o("left");
 assert.deepEqual(cellHint(worldPoint({x:0,y:1},obs),obs),{accessible:true,local:{x:0,y:1},cell:"яблоко",expression:"клетка(0, 1) = яблоко"});
 assert.deepEqual(cellHint(worldPoint({x:20,y:1},obs),obs),{accessible:false});
 assert.equal(relativeCell({x:0,y:-3},obs),undefined);
});

test("switching selected snake uses only that snake's actual view and local axes",()=>{
 const a=o("right"),b={...o("down"),origin:{x:12,y:15}};
 const apple=worldPoint({x:0,y:1},a);
 assert.deepEqual(cellHint(apple,a),{accessible:true,local:{x:0,y:1},cell:"яблоко",expression:"клетка(0, 1) = яблоко"});
 assert.equal(cellHint(apple,b).cell,"тело_соперника");
 assert.deepEqual(cellHint(a.origin,b),{accessible:false});
});

test("current matrix and arena share the same tick, previous is explicit",()=>{
 const before=o("up"),after={...o("right"),tick:8,origin:{x:11,y:15}};
 assert.deepEqual(visionSnapshot(after,before,8,false),{observation:after,phase:"current"});
 assert.deepEqual(visionSnapshot(after,before,8,true),{observation:before,phase:"before"});
 assert.deepEqual(visionSnapshot(after,before,8,false),{observation:after,phase:"current"});
});
test("partial instruction does not advance observation or arena",()=>{
 const frame=o("left");
 assert.deepEqual(visionSnapshot(frame,frame,7,false),{observation:frame,phase:"current"});
 assert.deepEqual(visionSnapshot(frame,frame,7,true),{observation:frame,phase:"before"});
});
test("dead or stale current observation is not substituted with a previous frame",()=>{
 const previous=o("up"),current={...o("up"),tick:8};
 assert.deepEqual(visionSnapshot(null,previous,8,false,false),{observation:null,phase:"current"});
 assert.deepEqual(visionSnapshot(current,previous,8,false,false),{observation:null,phase:"current"});
 assert.deepEqual(visionSnapshot(previous,previous,8,false),{observation:null,phase:"current"});
 assert.deepEqual(visionSnapshot(null,previous,8,true,false),{observation:previous,phase:"before"});
 assert.deepEqual(visionSnapshot(current,{...current,tick:9},8,true),{observation:current,phase:"current"});
});
