import test from "node:test";
import assert from "node:assert/strict";
import { markTrainingProgress, readTrainingProgress, writeTrainingProgress, quizPassed, trainingProgressKey } from "../src/trainingProgress.ts";
import {trainingLessons} from "../src/trainingLessons.ts";
test("practice and quiz progress remain independent and unique",()=>{
 const empty={practices:[],quizzes:[]};
 const practice=markTrainingProgress(empty,"practices","first");
 assert.deepEqual(empty,{practices:[],quizzes:[]});
 assert.deepEqual(practice,{practices:["first"],quizzes:[]});
 assert.equal(markTrainingProgress(practice,"practices","first"),practice);
 assert.deepEqual(markTrainingProgress(practice,"quizzes","first"),{practices:["first"],quizzes:["first"]});
 assert.deepEqual(markTrainingProgress(practice,"practices","lab"),{practices:["first","lab"],quizzes:[]});
});
test("all eleven tutorials have self-contained steps, examples and quiz explanations",()=>{
 assert.equal(Object.keys(trainingLessons).length,11);
 assert(trainingLessons.lab);
 for(const [id,lesson] of Object.entries(trainingLessons)){
  assert(lesson.title && lesson.goal && lesson.example.source && lesson.example.explanation,id);
  assert(lesson.steps.length>=2,id);
  assert(lesson.checks.length>=1,id);
  for(const check of lesson.checks){
    assert(check.correct>=0 && check.correct<check.options.length,id);
    assert.equal(check.explanations.length,check.options.length,id);
  }
  assert.equal(quizPassed({},lesson.checks),false);
  const answers=Object.fromEntries(lesson.checks.map((check,i)=>[i,check.correct]));
  assert.equal(quizPassed(answers,lesson.checks),true,id);
  assert.equal(quizPassed({...answers,0:(lesson.checks[0].correct+1)%lesson.checks[0].options.length},lesson.checks),false,id);
 }
});
test("stored progress uses its own key and survives reload",()=>{
 const saved=new Map([["arena-draft:v2:first","вперед"]]);
 const old=Object.getOwnPropertyDescriptor(globalThis,"localStorage");
 Object.defineProperty(globalThis,"localStorage",{configurable:true,value:{getItem:k=>saved.get(k)??null,setItem:(k,v)=>saved.set(k,v)}});
 try{
   assert.deepEqual(readTrainingProgress(),{practices:[],quizzes:[]});
   writeTrainingProgress({practices:["first","lab"],quizzes:["road-to-goal"]});
   assert(saved.has(trainingProgressKey)); assert.equal(saved.get("arena-draft:v2:first"),"вперед");
   assert.deepEqual(readTrainingProgress(),{practices:["first","lab"],quizzes:["road-to-goal"]});
 } finally { if(old)Object.defineProperty(globalThis,"localStorage",old);else Reflect.deleteProperty(globalThis,"localStorage"); }
});
