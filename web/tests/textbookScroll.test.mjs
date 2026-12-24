import test from "node:test";
import assert from "node:assert/strict";
import {chapterAt} from "../src/textbookScroll.ts";

test("chapter changes when its top crosses the reading line",()=>{
  assert.equal(chapterAt([{id:"a",top:-180},{id:"b",top:200}],160,false),"a");
  assert.equal(chapterAt([{id:"a",top:-240},{id:"b",top:140}],160,false),"b");
});
test("top, anchor and bottom select sensible chapters",()=>{
  const positions=[{id:"start",top:250},{id:"middle",top:600},{id:"reference",top:1300}];
  assert.equal(chapterAt(positions,160,false),"start");
  assert.equal(chapterAt(positions.map(c=>({...c,top:c.top-532})),160,false),"middle");
  assert.equal(chapterAt(positions,160,true),"reference");
  assert.equal(chapterAt([],160,false),undefined);
});
