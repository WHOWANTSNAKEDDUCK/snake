# Структура проекта для курсовой работы

```text
Алгоритм.Арена/
├── Cargo.toml, Cargo.lock         Workspace и зафиксированные зависимости Rust
├── START.cmd                     Локальная сборка и запуск в Windows
├── crates/
│   ├── arena-core/
│   │   ├── src/arena.rs            Дискретный шаг и столкновения
│   │   ├── src/competition.rs      Правила и сравнение результатов
│   │   ├── src/observation.rs      Наблюдение для алгоритма
│   │   └── tests/                 Игровые правила и инварианты
│   ├── snake-dsl/
│   │   ├── src/parser.rs           Разбор языка и внутренние инструкции
│   │   ├── src/runtime.rs          Исполнение команд и общий шаг
│   │   └── tests/                 Синтаксис, лимиты и совместное исполнение
│   └── arena-server/
│       ├── src/main.rs, lib.rs     Запуск, HTTP и WebSocket
│       ├── src/view.rs            Формат игрового кадра для клиента
│       ├── src/training.rs        Задания и тренировочные сессии
│       ├── src/admin/             Вход, уровни, соревнования, SQLite
│       │   ├── 001.sql … 005.sql   SQL-миграции базы
│       │   ├── store.rs            Хранение и обновление каталога (схема 6)
│       │   └── live/              Участники, фазы, матч, история
│       └── tests/                 Интеграции HTTP, SQLite и WS
├── web/
│   ├── package.json, package-lock.json
│   ├── vite.config.ts
│   └── src/                      Главная, редактор, Canvas, участник и панель
├── bots/dsl-examples/, bots/demo/  Программы на русском DSL
├── tools/                        Скрипты запуска
└── docs/                         Архитектура, правила, развёртывание и скриншоты
```
