import { useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowRight, BookOpen, CheckCircle2, X } from "lucide-react";
import type { LessonTutorial } from "./trainingLessons";
import { quizPassed, type TrainingProgress } from "./trainingProgress";
import "./training-tutorial.css";

export function TrainingProgressBar({ ids, progress, selected }: { ids: string[]; progress: TrainingProgress; selected: string }) {
  const solo = ids.filter(id => id !== "lab");
  const count = (values: string[]) => solo.filter(id => values.includes(id)).length;
  return <div className="training-progress" aria-label="Личный прогресс обучения">
    <div><strong>Практика {count(progress.practices)} / {solo.length || 10}</strong><progress max={Math.max(solo.length || 10,1)} value={count(progress.practices)} aria-label="Пройдено практических заданий"/></div>
    <div><strong>Квизы {count(progress.quizzes)} / {solo.length || 10}</strong><progress max={Math.max(solo.length || 10,1)} value={count(progress.quizzes)} aria-label="Пройдено мини-квизов"/></div>
    <small>Лаборатория: {progress.practices.includes("lab") ? "пройдена" : "не пройдена"}{progress.quizzes.includes("lab") ? " · квиз пройден" : ""}</small>
    {(progress.practices.includes(selected) || progress.quizzes.includes(selected)) && <small className="selected-progress"><CheckCircle2 size={12}/>{[progress.practices.includes(selected) && "Практика пройдена",progress.quizzes.includes(selected) && "Квиз пройден"].filter(Boolean).join(" · ")}</small>}
  </div>;
}

function MiniCoordinates() {
  const cells = Array.from({ length: 9 }, (_, i) => ({x: i%3-1, y: 1-Math.floor(i/3)}));
  return <figure className="lesson-mini-coordinates">
    <div className="lesson-coordinates-grid" aria-label="Голова в 0,0. Положительный Y вперёд, положительный X вправо. 1,1 — диагональ.">
      {cells.map(({x,y}) => <div key={x+","+y} className={x===0&&y===0?"center":x===1&&y===1?"diagonal":(x===0&&y===1)||(x===-1&&y===0)?"direction":""}>
        {x===0&&y===0?<strong>↑</strong>:x===0&&y===1?<strong>Прямо</strong>:x===-1&&y===0?<strong>Слева</strong>:x===1&&y===1?<strong>Диаг.</strong>:null}
        <small>({x}, {y})</small>
      </div>)}
    </div>
    <figcaption><strong>Координаты вокруг головы</strong><p>(0, 0) — голова; (0, 1) — прямо; (−1, 0) — слева; (1, 1) — клетка одновременно справа и впереди, по диагонали. Это схема обзора, а не карта задания.</p></figcaption>
  </figure>;
}

export function LessonTutorialDialog({ lesson, id, passedBefore, close, completeQuiz }: {
  lesson: LessonTutorial; id: string; passedBefore: boolean; close: () => void; completeQuiz: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const questions = useRef<HTMLElement>(null);
  const [answers, setAnswers] = useState<Record<number, number>>({});
  const allCorrect = quizPassed(answers, lesson.checks);
  useEffect(() => {
    const element = dialog.current;
    if (element && !element.open) element.showModal();
    return () => { if (element?.open) element.close(); };
  }, []);
  function answer(question: number, option: number) {
    const next = { ...answers, [question]: option };
    setAnswers(next);
    if (quizPassed(next, lesson.checks)) completeQuiz();
  }

  return <dialog ref={dialog} className="lesson-tutorial-dialog" aria-labelledby="mini-lesson-title"
    onClose={close} onCancel={event => { event.preventDefault(); close(); }}
    onClick={event => { if (event.target === event.currentTarget) close(); }}>
    <div className="lesson-tutorial-panel">
      <header className="lesson-tutorial-header">
        <div><small><BookOpen size={15}/> МИНИ-УРОК</small><h2 id="mini-lesson-title">{lesson.title}</h2></div>
        <button type="button" aria-label="Закрыть урок" className="lesson-tutorial-close" onClick={close}><X size={20}/></button>
      </header>
      <div className="lesson-tutorial-content">
        <p className="lesson-tutorial-goal">{lesson.goal}</p>
        <div className="lesson-tutorial-path" aria-label="Этапы урока"><span>01 · Разбор</span><ArrowRight size={14}/><span>02 · Проверка</span><ArrowRight size={14}/><span>03 · Практика</span></div>
        <section className="lesson-theory" aria-label="Разбор урока">
          <h3>Разбор</h3>
          <ol>{lesson.steps.map((step,i) => <li key={i}><span>{i+1}</span><div><strong>{step.title}</strong><p>{step.text}</p></div></li>)}</ol>
          {["road-to-goal","lower-detour","route"].includes(id) && <MiniCoordinates />}
          <figure className="lesson-example">
            <figcaption>{lesson.example.title}</figcaption>
            <pre className="lesson-example-code" data-source={lesson.example.source}><code>{lesson.example.source}</code></pre>
            <p>{lesson.example.explanation}</p>
          </figure>
          <small>Это пример для разбора. Он не вставляется в твой редактор.</small>
          <button type="button" className="lesson-quiz-jump" onClick={() => questions.current?.scrollIntoView({block:"start",behavior:"smooth"})}>К мини-вопросам <ArrowDown size={16}/></button>
        </section>
        <section className="lesson-quiz" ref={questions} aria-label="Мини-квиз">
          <div className="lesson-quiz-heading"><h3>Проверь себя</h3>{passedBefore && <span className="lesson-quiz-passed"><CheckCircle2 size={15}/> Квиз уже пройден</span>}</div>
          <p>Выбери ответ и прочитай объяснение. Если ошибся, можно попробовать ещё раз.</p>
          {lesson.checks.map((check,index) => {
            const selected = answers[index];
            return <div className="lesson-question" data-question={index} key={index}>
              <h4>{index+1}. {check.question}</h4>
              <div className="lesson-options" role="group" aria-label={"Вопрос " + (index+1)}>
                {check.options.map((option,i) => <button key={i} type="button" aria-pressed={selected === i}
                  className={selected === i ? i === check.correct ? "correct" : "incorrect" : undefined}
                  onClick={() => answer(index,i)}>{option}</button>)}
              </div>
              {selected !== undefined && <p className={"lesson-feedback " + (selected === check.correct ? "correct" : "incorrect")} role="status">
                <strong>{selected === check.correct ? "Верно!" : "Не совсем."}</strong> {check.explanations[selected]}</p>}
            </div>;
          })}
          {allCorrect && <div className="lesson-quiz-success" role="status"><CheckCircle2 size={18}/> Квиз пройден. Теперь попробуй написать алгоритм самостоятельно.</div>}
        </section>
      </div>
      <footer className="lesson-tutorial-footer">
        <small>Урок и квиз необязательны. Текущий код не изменится.</small>
        <button className="lesson-primary" onClick={close}>К практике <ArrowRight size={16}/></button>
      </footer>
    </div>
  </dialog>;
}
