import {useEffect,useRef,useState} from "react";
import type { Decision, Observation, Point } from "./api";
import {defaultArenaSettings,matrixRows,pointKey,visionSnapshot,type ArenaSettings} from "./visionCoordinates";
import "./debug-vision.css";
export {defaultArenaSettings,type ArenaSettings};
export function ArenaSettingsPanel({settings,onChange}:{settings:ArenaSettings;onChange:(s:ArenaSettings)=>void}) {
  const flags:[keyof Omit<ArenaSettings,"mode">,string][]=[["grid","Сетка"],["coordinates","Координаты"],["axes","Оси X и Y"],["outline","Граница обзора"]];
  return <div className="vision-settings">
    <label className="vision-settings-mode">Вид арены <select value={settings.mode} onChange={e=>onChange({...settings,mode:e.target.value as ArenaSettings["mode"]})}>
      <option value="whole">Вся арена</option><option value="dim">Затемнить вне обзора</option><option value="hidden">Скрыть вне обзора</option>
    </select></label>
    <div className="vision-settings-flags">{flags.map(([key,label])=><label key={key}><input type="checkbox" checked={settings[key]} onChange={e=>onChange({...settings,[key]:e.target.checked})}/>{label}</label>)}</div>
  </div>
}
const headingNames={up:"↑ вверх",right:"→ вправо",down:"↓ вниз",left:"← влево"};
const cells:Record<string,{symbol:string;label:string;className:string}> = {
  свободно:{symbol:"·",label:"Свободно",className:"empty"},
  стена:{symbol:"#",label:"Стена",className:"wall"},
  яблоко:{symbol:"●",label:"Яблоко",className:"food"},
  своя_голова:{symbol:"Я",label:"Своя голова",className:"own-head"},
  тело_свое:{symbol:"я",label:"Своё тело",className:"own-body"},
  голова_соперника:{symbol:"С",label:"Голова соперника",className:"other-head"},
  тело_соперника:{symbol:"с",label:"Тело соперника",className:"other-body"},
};
const cellInfo=(type:string|undefined)=>cells[type??""]??{symbol:"?",label:"Недоступно",className:"unknown"};
const fmt=(p:Point)=>"("+p.x+", "+p.y+")";
export function VisionPanel({current,previous,boardTick,subjectKey,alive=true}:{current?:Observation|null;previous?:Observation|null;boardTick:number;subjectKey:string;alive?:boolean}) {
  const [pastSubject,setPastSubject]=useState<string|null>(null);
  useEffect(()=>setPastSubject(null),[subjectKey]);
  const allowPrevious=!!previous && previous.tick<=boardTick;
  const {observation,phase}=visionSnapshot(current,previous,boardTick,allowPrevious && pastSubject===subjectKey,alive);
  const [style,setStyle]=useState<"graphic"|"symbol">("graphic");
  const matrix=useRef<HTMLDivElement>(null);
  const inspector=useRef<HTMLElement>(null);
  useEffect(()=>{
    const shell=matrix.current,section=inspector.current;
    const viewport=shell?.closest<HTMLElement>(".workspace-view-body");
    if(!shell||!section||!viewport||!observation)return;
    const count=observation.size+1;
    const fit=()=>{
      if(!viewport.clientWidth||!shell.clientWidth)return; // inactive tab
      const desktop=matchMedia("(min-width:691px)").matches;
      const natural=Math.min(34,Math.floor((shell.clientWidth-2)/count));
      // Compact matrices fit the actual free vertical space, not a guessed viewport height.
      const offset=shell.getBoundingClientRect().top-viewport.getBoundingClientRect().top+viewport.scrollTop;
      const height=Math.floor((viewport.clientHeight-offset-8)/count);
      if(observation.size<=13){
        shell.style.setProperty("--vision-cell",Math.max(16,Math.min(natural,desktop?height:34))+"px");
        shell.style.setProperty("--vision-matrix-max", "none");
      }else{
        shell.style.removeProperty("--vision-cell");
        shell.style.setProperty("--vision-matrix-max",desktop?Math.max(160,viewport.clientHeight-offset-8)+"px":"52vh");
      }
    };
    const observer=new ResizeObserver(fit);
    observer.observe(viewport);observer.observe(shell);
    fit();
    return()=>observer.disconnect();
  },[observation?.size]);
  const [highlight,setHighlight]=useState<Point[]>([]);
  useEffect(()=>setHighlight([]),[observation]);
  const chooser=<div className="vision-snapshot-options" role="group" aria-label="Снимок области видимости">
    <button type="button" aria-pressed={phase==="current"} onClick={()=>setPastSubject(null)}>Текущий снимок</button>
    <button type="button" aria-pressed={phase==="before"} disabled={!allowPrevious} onClick={()=>setPastSubject(subjectKey)}>Снимок перед ходом</button>
  </div>;
  if(!observation)return <section className="vision-inspector" aria-label="Глазами змейки">
    <div className="vision-options vision-options-row">{chooser}</div>
    <div className="vision-empty">{!alive?"Змейка погибла. Текущего обзора нет.":"Сейчас нет доступного текущего снимка области видимости."}{allowPrevious && " Можно открыть снимок перед последним ходом."}</div>
  </section>;
  const v=observation;
  const length=v.length;
  const selected=new Set(highlight.map(pointKey));
  const row=matrixRows(v),r=Math.floor(v.size/2);
  const hover=(points:Point[])=>({onMouseEnter:()=>setHighlight(points),onMouseLeave:()=>setHighlight([]),onFocus:()=>setHighlight(points),onBlur:()=>setHighlight([])});
  return <section ref={inspector} className="vision-inspector" aria-label="Глазами змейки">
    <div className="vision-meta"><strong>{phase==="before" ? "Снимок перед игровым ходом "+(v.tick+1) : "Текущий снимок после "+v.tick+" ходов"}</strong>
      <span>Тик {v.tick} · Обзор {v.size}×{v.size}</span><span>Направление {headingNames[v.direction]} · Длина {length ?? "—"}</span>
    </div>
    <div className="vision-options vision-options-row">
      {chooser}
      <div className="vision-style-options" role="group" aria-label="Представление матрицы"><button type="button" aria-pressed={style==="graphic"} onClick={()=>setStyle("graphic")}>Графическое</button>
      <button type="button" aria-pressed={style==="symbol"} onClick={()=>setStyle("symbol")}>Символьное</button></div>
    </div>
    <div ref={matrix} className="matrix-shell" tabIndex={0} role="region" aria-label="Матрица видимости. Плюс Y вперёд">
      <table className={"vision-grid vision-"+style} aria-label="Клетки в относительных координатах">
        <thead><tr><th className="vision-axis-corner">Y∖X</th>{row[0].cells.map(({x})=><th key={x} className={x===0?"vision-axis":""} scope="col">{x>0?"+"+x:x}</th>)}</tr></thead>
        <tbody>{row.map(({y,cells:items})=><tr key={y}><th scope="row" className={y===0?"vision-axis":""}>{y>0?"+"+y:y}</th>
          {items.map(({x,type})=>{const cell=cellInfo(type);const p={x,y};return <td key={x} data-cell={type} data-x={x} data-y={y}
            className={[cell.className,x===0||y===0?"vision-axis":"",x===0&&y===0?"vision-center":"",selected.has(pointKey(p))?"vision-highlight":""].join(" ")}
            title={fmt(p)+" · "+cell.label+" · клетка("+x+", "+y+") = "+type} aria-label={fmt(p)+" "+cell.label}>
            {style==="symbol"?<b>{cell.symbol}</b>:<span aria-hidden="true" className={"vision-cell-icon "+cell.className}>{cell.className==="own-head"?"↑":cell.className==="other-head"?"С":""}</span>}
          </td>})}
        </tr>)}</tbody>
      </table>
    </div>
    <p className="vision-hint">Голова всегда направлена вверх. Относительные X: −{r}…+{r}; Y: +{r}…−{r}.</p>
    <div className="vision-legend">{Object.entries(cells).map(([type,c])=><span key={type}><i className={"vision-cell-icon "+c.className}>{style==="symbol"?c.symbol:""}</i>{c.label}</span>)}</div>
    <div className="vision-arrays">
      <details><summary>Еда <code>еда</code> ({v.food.length})</summary>
        {v.food.length ? <ul>{v.food.map((p,i)=><li key={i}><button type="button" {...hover([p])}>[{i}] x = {p.x}, y = {p.y}</button></li>)}</ul> : <p>Нет видимых яблок</p>}
      </details>
      <details><summary>Соперники <code>соперники</code> ({v.opponents.length})</summary>
        {v.opponents.length ? <ul>{v.opponents.map((op,i)=><li key={op.id}><button type="button" {...hover(op.head?[op.head,...op.body]:op.body)}><strong>[{i}] Соперник №{op.id}</strong></button>
          {op.head?<button type="button" {...hover([op.head])}>Голова {fmt(op.head)}</button>:<span className="vision-hint">Голова вне обзора</span>}
          <span>Тело ({op.body.length})</span><div className="vision-segments">{op.body.map((p,j)=><button key={j} type="button" {...hover([p])}>{fmt(p)}</button>)}</div>
        </li>)}</ul>:<p>Нет видимых соперников</p>}
      </details>
      <details><summary>Собственное тело <code>свое_тело</code> ({v.own_body.length})</summary>
        {v.own_body.length?<div className="vision-segments">{v.own_body.map((p,i)=><button key={i} type="button" {...hover([p])}>[{i}] {fmt(p)}</button>)}</div>:<p>Нет видимых сегментов</p>}
      </details>
    </div>
  </section>;
}
type Typed={kind:string;value:unknown;count?:number;truncated?:boolean};
type Trace=Decision;
const typeNames:Record<string,string>={number:"Число",integer:"Число",int:"Число",bool:"Логический",boolean:"Логический",cell:"Клетка",string:"Строка",array:"Массив",point:"Координаты",opponent:"Соперник",object:"Объект",none:"Нет значения",null:"Нет значения"};
function typeOf(value:unknown){
  if(value===null)return "Нет значения";
  if(Array.isArray(value))return "Массив";
  switch(typeof value){case "number":return "Число";case "boolean":return "Логический";case "string":return "Строка";case "object":return "Объект";default:return "—";}
}
function isTyped(value:unknown):value is Typed{
  return Boolean(value && typeof value==="object" && "kind" in value && "value" in value && typeof (value as Typed).kind==="string");
}
function ValueTree({value,depth=0}:{value:unknown;depth?:number}){
  if(isTyped(value)){
    const object=value.kind==="opponent" && value.value && typeof value.value==="object" ? value.value as {body?:unknown[];body_count?:number}:null;
    const total=object?.body_count ?? value.count;
    const shown=object?.body?.length ?? (Array.isArray(value.value)?value.value.length:undefined);
    return <><ValueTree value={value.value} depth={depth}/>{value.truncated&&<small className="variable-truncated">{shown!==undefined&&total!==undefined?"Показано "+shown+" из "+total:"Показана часть значения"}</small>}</>;
  }
  if(value===null||value===undefined)return <span>нет</span>;
  if(typeof value==="boolean")return <span>{value?"Истина":"Ложь"}</span>;
  if(typeof value!=="object")return <code>{String(value)}</code>;
  if(depth>=12)return <code>{JSON.stringify(value)}</code>;
  return <CompositeTree value={value} depth={depth}/>;
}
function CompositeTree({value,depth}:{value:object;depth:number}){
  const [open,setOpen]=useState(false),[page,setPage]=useState(0);
  const items=Object.entries(value),isArray=Array.isArray(value);
  const pageSize=40,maxPage=Math.max(0,Math.ceil(items.length/pageSize)-1),index=Math.min(maxPage,page);
  return <details className="variable-tree" onToggle={event=>setOpen(event.currentTarget.open)}>
    <summary>{isArray?"Массив":"Объект"} ({items.length})</summary>
    {open&&<>
      {items.slice(index*pageSize,(index+1)*pageSize).map(([name,item])=><div key={name}><span className="variable-key">{isArray?"["+name+"]":name}</span> <ValueTree value={item} depth={depth+1}/></div>)}
      {maxPage>0&&<nav className="variable-pages" aria-label="Страницы значения">
        <button type="button" disabled={index===0} onClick={()=>setPage(index-1)}>Назад</button>
        <span>{index*pageSize+1}–{Math.min(items.length,(index+1)*pageSize)} из {items.length}</span>
        <button type="button" disabled={index===maxPage} onClick={()=>setPage(index+1)}>Далее</button>
      </nav>}
    </>}
  </details>;
}

export function VariablesPanel({decision,currentTick,runId}:{decision?:Trace|null;currentTick:number;runId:string}){
  const values:Record<string,Typed>=decision?.typed_variables ?? Object.fromEntries(Object.entries(decision?.variables??{}).map(([name,value])=>[name,{kind:"представление",value}]));
  const serialized=JSON.stringify(values);
  const previous=useRef<{runId:string;values:Record<string,string>}|null>(null);
  const [changed,setChanged]=useState<Set<string>>(new Set());
  useEffect(()=>{
    const next=Object.fromEntries(Object.entries(JSON.parse(serialized) as Record<string,Typed>).map(([k,v])=>[k,JSON.stringify(v)]));
    const prior=previous.current;
    setChanged(new Set(prior?.runId===runId?Object.keys(next).filter(k=>prior.values[k]!==next[k]):[]));
    previous.current={runId,values:next};
    const timer=window.setTimeout(()=>setChanged(new Set()),800);
    return()=>window.clearTimeout(timer);
  },[serialized,runId]);
  if(!decision)return <div className="vision-empty">Тик {currentTick}. Выполни игровой шаг или шаг кода, чтобы появились переменные и решение.</div>;
  return <section className="variables-panel" aria-label="Переменные">
    <div className="vision-meta"><strong>Состояние программы · тик {decision.observation.tick}</strong>
      <span>Входной снимок перед ходом {decision.observation.tick+1} · Арена после {currentTick} ходов</span>
      <span>Строка: {decision.line??"—"} · {decision.instruction!==undefined?"Инструкция №"+decision.instruction:"Инструкция ещё не выполнена"}</span>
      <span>Последнее условие: <strong>{decision.condition==null?"—":decision.condition?"Истина":"Ложь"}</strong>{decision.condition_line?" · строка "+decision.condition_line:""}</span>
      <span>Решение: <strong>{decision.default_forward?"Вперёд по умолчанию":decision.movement??(decision.complete?"Нет решения":"Ожидает команды")}</strong></span>
    </div>
    {Object.keys(values).length?<div className="variable-table-wrap"><table className="variable-table"><thead><tr><th>Название</th><th>Тип</th><th>Значение</th></tr></thead><tbody>
      {Object.entries(values).map(([name,item])=><tr key={name} className={changed.has(name)?"variable-changed":""}><th scope="row">{name}</th><td>{typeNames[item.kind]??item.kind??typeOf(item.value)}</td><td><ValueTree value={item}/></td></tr>)}
    </tbody></table></div>:<p className="vision-empty">Пользовательских переменных пока нет.</p>}
  </section>;
}
