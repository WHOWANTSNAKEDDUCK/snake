// Учебник русскоязычного DSL «Алгоритм.Арена».
import { useEffect, useState, type ReactNode } from "react";
import { ArrowRight, BookOpen, Check, Copy, Navigation2, Target } from "lucide-react";
import { Brand } from "./Brand";
import { chapterAt } from "./textbookScroll";
import "./textbook.css";

const chapters = [
  ["start", "Первый шаг"],
  ["coordinates", "Координаты и обзор"],
  ["conditions", "Условия и логика"],
  ["variables", "Переменные и вычисления"],
  ["arrays", "Массивы объектов"],
  ["loops", "Циклы"],
  ["strategy", "Своя стратегия"],
  ["debug", "Проверка и ошибки"],
  ["reference", "Справочник"],
] as const;

export const examples = {
  first: "вперед",
  avoid: "если клетка(0, 1) = стена\n    направо\nиначе\n    вперед\nконец",
  safe: "прямо = клетка(0, 1) = свободно или клетка(0, 1) = пища\nсправа = клетка(1, 0) = свободно или клетка(1, 0) = пища\nесли прямо\n    вперед\nиначе если справа\n    направо\nиначе\n    налево\nконец",
  values: "минимум = 999\nцель_х = -2\nрасстояние = модуль(цель_х) + 3\nнайдена = расстояние < минимум",
  index: "если количество(еда) > 0\n    плод = еда[0]\n    расстояние = модуль(плод.x) + модуль(плод.y)\nконец",
  enemy: "для каждого враг из соперники\n    если есть_голова(враг)\n        х = враг.голова.x\n        у = враг.голова.y\n    конец\n    для каждого часть из враг.тело\n        х_тела = часть.x\n    конец\nконец",
  repeat: "сумма = 0\nповторить 3 раз\n    сумма = сумма + 1\nконец\nвперед",
  strategy: [
    "# Ищем ближайшее видимое яблоко",
    "минимум = 9999",
    "цель_х = 0",
    "цель_у = 0",
    "найдена = ложь",
    "для каждого плод из еда",
    "    расстояние = модуль(плод.x) + модуль(плод.y)",
    "    если расстояние < минимум",
    "        минимум = расстояние",
    "        цель_х = плод.x",
    "        цель_у = плод.y",
    "        найдена = истина",
    "    конец",
    "конец",
    "",
    "# Проверяем три возможных шага",
    "прямо = клетка(0, 1) = свободно или клетка(0, 1) = пища",
    "справа = клетка(1, 0) = свободно или клетка(1, 0) = пища",
    "слева = клетка(-1, 0) = свободно или клетка(-1, 0) = пища",
    "",
    "если найдена и цель_у > 0 и прямо",
    "    вперед",
    "иначе если найдена и цель_х > 0 и справа",
    "    направо",
    "иначе если найдена и цель_х < 0 и слева",
    "    налево",
    "иначе если прямо",
    "    вперед",
    "иначе если справа",
    "    направо",
    "иначе если слева",
    "    налево",
    "иначе",
    "    вперед",
    "конец",
  ].join("\n"),
};

function CodeBlock({ title, source }: { title: string; source: string }) {
  const [copied, setCopied] = useState(false);
  const [copyError, setCopyError] = useState(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(source);
      setCopied(true); setCopyError(false);
      window.setTimeout(() => setCopied(false), 1800);
    } catch { setCopyError(true); }
  }
  return <figure className="book-code" data-source={source}>
    <figcaption><span>{title}</span><button type="button" onClick={copy} aria-label={"Копировать: " + title}>{copied ? <Check size={15}/> : <Copy size={15}/>} {copied ? "Скопировано" : "Копировать"}</button></figcaption>
    <pre><code>{source.split("\n").map((line, i) => <span className={"book-code-line"+(line.trimStart().startsWith("#") ? " book-comment" : "")} key={i}><i aria-hidden="true">{i + 1}</i>{line || " "}</span>)}</code></pre>
    {copyError && <p role="status">Не удалось скопировать автоматически. Выдели код вручную.</p>}
  </figure>;
}

function Section({ id, n, title, lead, children }: { id: string; n: string; title: string; lead?: string; children: ReactNode }) {
  return <section className="book-chapter" id={id} aria-labelledby={id+"-title"}>
    <span className="book-chapter-number">ГЛАВА {n}</span>
    <h2 id={id+"-title"}>{title}</h2>
    {lead && <p className="book-lead">{lead}</p>}
    {children}
  </section>;
}
function Note({ children }: { children: ReactNode }) { return <aside className="book-note">{children}</aside>; }
function Rows({ first = "Команда", second = "Что означает", rows }: {first?:string;second?:string;rows: readonly (readonly [string,string])[]}) {
  return <div className="book-table-wrap"><table className="book-table"><thead><tr><th scope="col">{first}</th><th scope="col">{second}</th></tr></thead>
    <tbody>{rows.map(([syntax,description]) => <tr key={syntax}><td><code>{syntax}</code></td><td>{description}</td></tr>)}</tbody></table></div>;
}

const movement = [["вперед","Один шаг по текущему направлению."],["налево","Поворот головы на 90° влево и шаг."],["направо","Поворот головы на 90° вправо и шаг."]] as const;
const cellTypes = [
  ["свободно", "Пустая клетка."],
  ["стена", "Препятствие или край карты внутри области обзора."],
  ["пища / яблоко", "Яблоко; оба обозначения равнозначны."],
  ["своя_голова", "Голова собственной змейки."],
  ["тело_свое", "Видимый сегмент своего тела."],
  ["голова_соперника", "Видимая голова другой змейки."],
  ["тело_соперника", "Видимый сегмент другой змейки."],
  ["невидимо", "Клетка находится за пределами обзора."],
] as const;

function RelativeGrid() {
  const cells = Array.from({length: 25}, (_, i) => ({x:i%5-2,y:2-Math.floor(i/5)}));
  return <figure className="book-grid-figure"><div className="book-grid-axis"><span>+Y · вперёд ↑</span><span>+X · вправо →</span></div>
    <div className="book-relative-grid" aria-label="Пример относительных координат: голова (0,0), вперёд вверх, справа положительный X">
      {cells.map(({x,y}) => <div key={x+","+y} className={x===0&&y===0?"book-center":x===0&&y===-1?"book-body":x===1&&y===1?"book-apple":x===0||y===0?"book-grid-highlight":""}>
        {x===0&&y===0 ? <Navigation2 size={21} aria-hidden="true"/> : x===1&&y===1 ? <span className="book-apple-dot"/> : null}
        <small>({x}, {y})</small>
      </div>)}
    </div><figcaption>Голова в центре, яблоко справа и впереди, в точке (1, 1). Координаты вращаются вместе со змейкой.</figcaption>
  </figure>;
}

type ChapterId = typeof chapters[number][0];
function hashChapter(): ChapterId | undefined {
  return chapters.find(([id]) => "#" + id === location.hash)?.[0];
}

function useActiveChapter() {
  const [active, setActive] = useState<ChapterId>(() => hashChapter() ?? chapters[0][0]);
  useEffect(() => {
    let frame = 0;
    function measure() {
      frame = 0;
      const positions = chapters.flatMap(([id]) => {
        const element = document.getElementById(id);
        return element ? [{ id, top: element.getBoundingClientRect().top }] : [];
      });
      const scroller = document.scrollingElement;
      const atBottom = !!scroller && scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight <= 3;
      const id = chapterAt(positions, Math.min(160, innerHeight * 0.23), atBottom);
      if (id) setActive(id);
    }
    function schedule() {
      if (!frame) frame = requestAnimationFrame(measure);
    }
    function goToHash() {
      const id = hashChapter();
      if (id) {
        setActive(id);
        document.getElementById(id)?.scrollIntoView({ block: "start" });
      }
      schedule();
    }
    window.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    window.addEventListener("hashchange", goToHash);
    const observer = new ResizeObserver(schedule);
    observer.observe(document.body);
    // The page is lazy-loaded; a direct #chapter link must also work on initial render.
    goToHash();
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      window.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
      window.removeEventListener("hashchange", goToHash);
    };
  }, []);
  return [active, setActive] as const;
}

export default function Textbook() {
  const [activeChapter, setActiveChapter] = useActiveChapter();
  return <div className="textbook">
    <header className="top"><div className="shell top-inner book-top"><Brand/><nav aria-label="Разделы учебника"><a className="link-button" href="/">Главная</a><a href="/training" className="book-primary">К тренировке <ArrowRight size={16}/></a></nav></div></header>
    <main className="shell book-shell">
      <section className="book-intro">
        <div className="book-kicker"><BookOpen size={19}/> УЧЕБНИК · РУССКОЯЗЫЧНЫЙ DSL</div>
        <h1>Научи змейку<br/>принимать решения.</h1>
        <p>От первого шага до собственной стратегии: как устроен язык, что видит змейка, как использовать данные и проверять программу.</p>
      </section>
      <div className="book-layout">
        <aside className="book-sidebar"><h2>Содержание</h2><nav aria-label="Главы учебника">{chapters.map(([id,title],i) => <a href={"#"+id} key={id} aria-current={id === activeChapter ? "location" : undefined} onClick={() => setActiveChapter(id)}><span>{String(i+1).padStart(2,"0")}</span>{title}</a>)}</nav><a className="book-primary" href="/training">Практиковаться <ArrowRight size={16}/></a></aside>
        <div className="book-mobile-chapter">
          <label><span>Текущая глава</span><select aria-label="Текущая глава" value={activeChapter} onChange={event => {
            const id = event.target.value as ChapterId;
            setActiveChapter(id);
            if (location.hash === "#" + id) document.getElementById(id)?.scrollIntoView({ block: "start" });
            else location.hash = id;
          }}>{chapters.map(([id,title],i) => <option key={id} value={id}>{String(i+1).padStart(2,"0")} · {title}</option>)}</select></label>
        </div>
        <article className="book-content">
          <Section id="start" n="01" title="Первый шаг" lead="В языке мы не управляем змейкой вручную. Мы пишем алгоритм, который выбирает её следующий ход.">
            <div className="book-flow">{["Снимок поля","Запуск алгоритма","Выбор направления","Шаг всеми змейками"].map((item,i) => <div key={item}><span>{i+1}</span>{item}</div>)}</div>
            <p>Каждый игровой тик начинается с нового снимка. Твоя программа выполняется <strong>с первой строки</strong>. Как только выбрано направление, выполнение заканчивается, и змейка делает один шаг. Если код закончился без команды движения, змейка автоматически идёт прямо.</p>
            <Rows rows={movement}/>
            <CodeBlock title="Первый алгоритм" source={examples.first}/>
            <Note>Команды относительные, не привязаны к экрану. Разворота назад нет. Не нужно писать бесконечный цикл: повторение программы выполняет движок.</Note>
          </Section>
          <Section id="coordinates" n="02" title="Координаты и обзор" lead="Алгоритм видит только квадрат клеток вокруг своей головы.">
            <div className="book-coordinate-layout"><RelativeGrid/><div><p>Голова всегда находится в (0, 0). X положительный вправо, отрицательный влево. Y положительный вперёд, отрицательный назад.</p>
              <Rows first="Координата" second="Относительно головы" rows={[["(0, 1)","Впереди"],["(1, 0)","Справа"],["(-1, 0)","Слева"],["(0, -1)","Позади"]]}/>
            </div></div>
            <p>При обзоре 11×11 видимы координаты от −5 до +5 по каждой оси. Преподаватель может установить другой нечётный размер от 3 до 41. За пределами квадрата информация неизвестна.</p>
            <h3>Функция <code>клетка(x, y)</code></h3>
            <p>Возвращает тип клетки на текущем снимке. Например, <code>клетка(0, 1) = стена</code> проверяет, не находится ли впереди препятствие.</p>
            <Rows first="Значение клетки" rows={cellTypes}/>
            <Note>Свободная клетка не гарантирует безопасность. Соперник может выбрать ту же клетку в этот тик. Снимок не обновляется между строками программы.</Note>
          </Section>
          <Section id="conditions" n="03" title="Условия и логика" lead="Условия решают, какой фрагмент кода выполнить в зависимости от ситуации.">
            <CodeBlock title="Проверка стены перед головой" source={examples.avoid}/>
            <p>После <code>если</code> записывается логическое выражение. Если оно истинно, выполняется блок под ним. <code>иначе если</code> проверяет дополнительное условие, <code>иначе</code> работает, если ни одна проверка не подошла. Блок завершает <code>конец</code>.</p>
            <Rows first="Операторы" rows={[["=, ==, !=","Равенство и неравенство."],["<, <=, >, >=","Сравнение чисел."],["и","Оба условия истинны; если первое ложно, второе не вычисляется."],["или","Хотя бы одно условие истинно; если первое истинно, второе не вычисляется."],["не","Отрицание условия."],["истина, ложь","Логические значения."]]}/>
            <CodeBlock title="Две проверки безопасности" source={examples.safe}/>
            <Note>В этом примере поворот налево — запасной вариант без проверки. Улучшить его можно отдельной проверкой левой клетки.</Note>
          </Section>
          <Section id="variables" n="04" title="Переменные и вычисления" lead="Переменные помогают сохранить промежуточный результат и использовать его в следующих строках.">
            <CodeBlock title="Числа, присваивание и логическое значение" source={examples.values}/>
            <p><code>имя = выражение</code> записывает вычисленное значение. В условии <code>=</code> означает сравнение. Переменную необходимо сначала создать, затем читать. Тип значения задаётся первым присваиванием; при повторной записи сохраняй его. Имя может содержать буквы, цифры после первого символа и знак подчёркивания. Комментарий начинается с <code>#</code> и не исполняется.</p>
            <Rows first="Конструкция" rows={[["+  -  *","Сложение, вычитание, умножение целых чисел."],["/  %","Целочисленное деление с округлением к нулю и остаток."],["(выражение)","Явный порядок вычисления."],["модуль(n)","Абсолютное значение числа."],["нет","Отсутствующее значение."]]}/>
            <Note>Переменные живут только внутри одного тика. Они сбрасываются перед следующим запуском; нельзя рассчитывать на значение с прошлого шага.</Note>
          </Section>
          <Section id="arrays" n="05" title="Массивы объектов" lead="Видимые яблоки и сегменты змей доступны как коллекции, чтобы не проверять все клетки вручную.">
            <Rows first="Массив" second="Что хранит" rows={[["еда","Видимые яблоки; у каждой точки поля .x и .y."],["свое_тело","Видимые сегменты своего тела; поля .x и .y."],["соперники","Объекты видимых соперников; поля .id, .голова, .тело."]]}/>
            <p>Индексы начинаются с 0. <code>количество(еда)</code> возвращает длину массива. Перед обращением к <code>еда[0]</code> проверь, что массив не пуст.</p>
            <CodeBlock title="Координаты первого видимого яблока" source={examples.index}/>
            <h3>Как читать соперников</h3>
            <p><code>враг.id</code> — идентификатор. <code>враг.голова</code> содержит координаты, если голова видна; иначе это <code>нет</code>. Проверяй <code>есть_голова(враг)</code> перед обращением к <code>враг.голова.x</code>. <code>враг.тело</code> содержит только видимые сегменты тела, а не все клетки змеи.</p>
            <CodeBlock title="Видимые головы и сегменты" source={examples.enemy}/>
            <Note>Первое яблоко массива не обязано быть ближайшим. Если нужна ближайшая еда, сравни расстояния самостоятельно.</Note>
          </Section>
          <Section id="loops" n="06" title="Циклы" lead="Циклы позволяют повторять вычисления в рамках одного игрового тика.">
            <h3>Повторить заданное число раз</h3>
            <CodeBlock title="Конечный цикл" source={examples.repeat}/>
            <p>Значение <code>сумма</code> станет равным 3. Цикл не переместит змейку три раза: движение происходит один раз после команды <code>вперед</code>.</p>
            <h3>Перебор элементов</h3>
            <p><code>для каждого имя из массив</code> последовательно присваивает переменной каждый элемент. Внутри можно проверять условия и использовать другие циклы. Каждый блок закрывается отдельным <code>конец</code>. Если массив пуст, тело цикла не выполняется.</p>
            <Note>Если внутри цикла встречается команда направления, она завершает весь запуск программы, а не только текущую итерацию.</Note>
          </Section>
          <Section id="strategy" n="07" title="Своя стратегия" lead="Объедини массивы, координаты, переменные и проверки клеток в один алгоритм.">
            <div className="book-strategy"><Target size={23}/><div><strong>Цель: искать еду и избегать препятствий.</strong><p>Манхэттенское расстояние — сумма модулей X и Y. Это простая оценка числа клеток до яблока без учёта препятствий.</p></div></div>
            <ol className="book-steps"><li>Перебрать видимые яблоки.</li><li>Сохранить координаты яблока с минимальным расстоянием.</li><li>Проверить наличие свободного места или еды в трёх направлениях.</li><li>Выбрать наиболее подходящее направление.</li></ol>
            <CodeBlock title="Алгоритм поиска видимой еды" source={examples.strategy}/>
            <p>Это пример, а не гарантированно выигрышная стратегия. Он не строит маршрут между стенами и не предсказывает следующий ход соперника. Можно развивать его, сравнивая расстояния соперников, проверяя длинные проходы и оценивая риск столкновения.</p>
          </Section>
          <Section id="debug" n="08" title="Проверка и ошибки" lead="Запускай программу постепенно: сначала проверка, затем отдельная инструкция или игровой тик.">
            <div className="book-debug-cards">{[["Шаг кода","Выполняет следующую инструкцию, показывает строку и переменные."],["Шаг игры","Исполняет остаток программы и применяет ровно один игровой тик."],["Глазами змейки","Текущий снимок совпадает с тиком арены. Прошлый предходовой кадр открывается отдельной кнопкой."],["Переменные","Значения, последнее проверенное условие и направление."]].map(([title,desc])=><div key={title}><h3>{title}</h3><p>{desc}</p></div>)}</div>
            <p>Если алгоритм содержит ошибку, редактор покажет её строку и столбец. Проверяй закрытие блоков, имена переменных и индексы. Деление на ноль, обращение к отсутствующему значению и выход за границы массива дают ошибку.</p>
            <Rows first="Пример ошибки" second="Что произошло" rows={[["если клетка(0, 1) = стена","Блок отсутствует или не закрыт словом конец."],["число = 1 / 0","Деление на ноль."],["точка = еда[999]","Индекс находится вне массива."],["расстояние = неизвестно + 1","Переменная не определена."],["х = враг.голова.x","Ошибка, если голова не видна."]]}/>
            <h3>Лимиты исполнения</h3>
            <Rows first="Ограничение" second="По умолчанию" rows={[["Размер текста","16 КиБ."],["Непустые строки","До 1024."],["Переменные","До 128."],["Токены в строке","До 160."],["Вложенность","До 32 блоков."],["Количество повторений","До 1000 за цикл."],["Вычисления","До 10 000 операций за тик."]]}/>
            <Note>На учебных уровнях часть конструкций может быть недоступна. Начинай с движений, затем пробуй условия и циклы. Полный язык доступен на продвинутых заданиях и демо-арене.</Note>
            <a className="book-primary" href="/training">Открыть тренировку <ArrowRight size={16}/></a>
          </Section>
          <Section id="reference" n="09" title="Справочник языка" lead="Быстрый список основных конструкций и встроенных данных.">
            <Rows rows={[
              ...movement,
              ["клетка(x, y)","Тип клетки в относительном обзоре."],
              ["модуль(n)","Абсолютное значение числа."],
              ["количество(массив)","Длина массива."],
              ["есть_голова(соперник)","Видима ли голова этого соперника."],
              ["еда, свое_тело, соперники","Встроенные массивы видимых объектов."],
              ["имя = выражение","Присвоить значение переменной."],
              ["если … / иначе если … / иначе / конец","Условное ветвление."],
              ["повторить N раз … конец","Конечный цикл вычислений."],
              ["для каждого имя из массив … конец","Перебор элементов массива."],
              ["массив[индекс], объект.поле","Доступ к элементу или свойству."],
              ["# комментарий","Текст до конца строки не выполняется."],
            ]}/>
            <div className="book-finish"><BookOpen size={25}/><div><h3>Знания закрепляются на практике</h3><p>Начни с одиночного задания, затем испытай собственный алгоритм в общей арене.</p></div><a className="book-primary" href="/training">В тренировку <ArrowRight size={16}/></a></div>
          </Section>
        </article>
      </div>
    </main>
  </div>;
}
