// Главная страница с выбором тренировки, входа по коду и панели преподавателя.

import { ArrowDown, ArrowRight, ArrowUpRight, GraduationCap } from "lucide-react";
import { Brand } from "./Brand";
import { ReturnLink } from "./live/Pages";
import { ParticleBackground } from "./ParticleBackground";
import "./landing.css";

const steps = [
  ["Напиши алгоритм", "Используй простые команды на русском языке, чтобы научить змейку двигаться и принимать решения."],
  ["Проверь стратегию", "Запусти алгоритм на тренировочном поле, найди ошибки и улучши своё решение."],
  ["Выйди на арену", "Соревнуйся с другими участниками на общем поле. Побеждает лучший алгоритм."],
];

const modes = [
  {
    title: "Охота за едой",
    text: "Собери больше еды, чем соперники. Каждая ягода приносит очки и увеличивает длину змейки.",
    grid: ["...#.....", "..aA.*...", "..a.....*", "*.......b", "....*.Bbb"],
  },
  {
    title: "Последний выживший",
    text: "Уклоняйся от столкновений и пополняй энергию едой. Последняя живая змейка побеждает.",
    grid: ["..*......", ".aaaaA...", "......Bbb", "....#....", ".*......."],
  },
  {
    title: "Захват пространства",
    text: "Расти на каждом ходу и оставляй себе пути отхода. Тела выбывших змей остаются на поле.",
    grid: ["aaaa.....", "a..a.ccc.", "a..A.c.c.", "a....c.c.", "aa...ccc."],
  },
];

const cellColors: Record<string, string> = {
  a: "snake", A: "head", b: "rival", B: "rival-head", c: "fallen", "*": "food", "#": "obstacle",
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
          <a href="#modes">Режимы игры</a>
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
          <h2>Соревновательные режимы</h2>
          <div className="landing-mode-grid">
            {modes.map(mode => <article key={mode.title}>
              <ModeBoard rows={mode.grid} />
              <h3>{mode.title}</h3>
              <p>{mode.text}</p>
            </article>)}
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
