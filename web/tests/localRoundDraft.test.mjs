import test from "node:test";
import assert from "node:assert/strict";
import {draftRecovery,roundDraftKey,readRoundDraft,keepRoundDraft} from "../src/live/localDraft.ts";

test("rounds and participants have separate local drafts",()=>{
  assert.notEqual(roundDraftKey("12",1,0),roundDraftKey("12",1,1));
  assert.notEqual(roundDraftKey("12",1,0),roundDraftKey("12",2,0));
  assert.notEqual(roundDraftKey("12",1,0),roundDraftKey("13",1,0));
});
test("accepted source initializes a new round if no local draft",()=>{
  assert.deepEqual(draftRecovery(null,"вперед",4),{initial:"вперед",dirty:false,conflict:null});
});
test("same-revision draft is recoverable without accepting it",()=>{
  const local={source:"направо",baseRevision:4};
  assert.deepEqual(draftRecovery(local,"вперед",4),{initial:"направо",dirty:true,conflict:null});
});
test("stale local draft is offered for explicit recovery and never overwrites newer source",()=>{
  const local={source:"налево",baseRevision:4};
  assert.deepEqual(draftRecovery(local,"направо",5),{initial:"направо",dirty:false,conflict:local});
  assert.deepEqual(draftRecovery({...local,source:"направо"},"направо",5),{initial:"направо",dirty:false,conflict:null});
});
test("storage failure or disabled storage does not prevent server draft use",()=>{
  assert.equal(readRoundDraft(null),null);
  assert.doesNotThrow(()=>keepRoundDraft(null,{source:"вперед",baseRevision:1}));
});
