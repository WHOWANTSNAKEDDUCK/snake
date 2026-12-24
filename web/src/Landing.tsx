// Главная страница с выбором тренировки, входа по коду и панели преподавателя.

import { ArrowDown, ArrowRight, ArrowUpRight, GraduationCap } from "lucide-react";
import { Brand } from "./Brand";
import { ReturnLink } from "./live/Pages";
import { ParticleBackground } from "./ParticleBackground";
import "./landing.css";

const steps = [
  ["Напиши алгоритм", "Змейка движется сама. На каждом шаге твой код выбирает: вперёд, налево или направо относительно головы."],
  ["Проверь стратегию", "Запускай код по шагам и смотри, какие клетки видит змейка и почему выбирает поворот."],
  ["Выйди на арену", "Сдай стратегию, сыграй раунд и улучшай алгоритм перед следующим матчем."],
];

const rules = [
  ["Собирай ягоды", "Каждое яблоко увеличивает длину змейки. Новое яблоко сразу появляется на свободной клетке: количество еды постоянно."],
  ["Оставайся в игре", "Избегай стен и столкновений. При столкновении голов обе погибают независимо от длины. Тело погибшей исчезает."],
  ["Займи первое место", "Живые всегда выше погибших. Среди живых решает длина, среди погибших — прожитые тики, затем длина. Если погибли все, победителя нет."],
];
const exampleBoard = ["...#.....", "..aA.*...", "..a.....*", "*.......b", "....*.Bbb"];

const cellColors: Record<string, string> = {
  a: "snake", A: "head", b: "rival", B: "rival-head", "*": "food", "#": "obstacle",
};

function ModeBoard({ rows }: { rows: string[] }) {
  return <div className="landing-board" aria-hidden="true">
    {rows.join("").split("").map((cell, index) => (
      <span className="landing-board-cell" key={index}><i data-cell={cellColors[cell]} /></span>
    ))}
  </div>;
}

export function Landing() {
  return <div className="landing-page">
    <header className="landing-header">
      <div className="landing-shell landing-nav">
        <Brand />
        <nav aria-label="Разделы главной страницы">
          <a href="#how">Как это работает</a>
          <a href="#modes">Правила игры</a>
          <a href="/textbook">Учебник</a>
        </nav>
        <a className="landing-teacher-link" href="/admin"><GraduationCap size={19} aria-hidden="true" />Преподавателю</a>
      </div>
    </header>
    <main>
      <section className="landing-hero" aria-labelledby="landing-title">
        <ParticleBackground />
        <div className="landing-shell landing-hero-inner">
          <div className="landing-intro">
            <h1 id="landing-title">Пиши код.<br />Создавай стратегии.<br /><span>Побеждай.</span></h1>
            <p>«Алгоритм.Арена» — соревновательная площадка, где ты программируешь змейку на русском языке, создаёшь собственную стратегию и сражаешься с алгоритмами других участников на общем игровом поле.</p>
            <div className="landing-actions">
              <a className="landing-button landing-primary" href="/join">Участвовать в соревновании <ArrowUpRight size={19} aria-hidden="true" /></a>
              <a className="landing-button landing-outline" href="/training">Попробовать тренировку</a>
            </div>
            <ReturnLink />
          </div>
          <a href="#how" className="landing-scroll" aria-label="Как это работает"><ArrowDown size={20} aria-hidden="true" /></a>
        </div>
      </section>
      <section className="landing-shell landing-section" id="how">
        <h2>Как это работает</h2>
        <ol className="landing-steps">
          {steps.map(([title, description], index) => <li key={title}>
            <span className="landing-step-number" aria-hidden="true">0{index + 1}</span>
            <h3>{title}</h3>
            <p>{description}</p>
          </li>)}
        </ol>
      </section>
      <section className="landing-modes" id="modes">
        <div className="landing-shell landing-section">
          <h2>Выживание</h2>
          <div className="landing-survival">
            <ModeBoard rows={exampleBoard} />
            <ol className="landing-rules">
              {rules.map(([title, detail], i) => <li key={title}>
                <span className="landing-step-number">0{i + 1}</span><div><h3>{title}</h3><p>{detail}</p></div>
              </li>)}
            </ol>
          </div>
        </div>
      </section>
      <section className="landing-shell landing-section landing-educators">
        <div>
          <h2>Программирование становится соревнованием.</h2>
          <p>Создавайте собственные уровни, организуйте соревнования для школьников, управляйте временем и наблюдайте за работой алгоритмов на общем экране.</p>
        </div>
        <a className="landing-button landing-primary" href="/admin">Панель преподавателя <ArrowRight size={19} aria-hidden="true" /></a>
      </section>
    </main>
  </div>;
}
