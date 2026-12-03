CREATE TABLE administrator (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    password_hash TEXT NOT NULL
);
CREATE TABLE levels (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    definition TEXT NOT NULL
);
CREATE TABLE competitions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT UNIQUE NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    players INTEGER NOT NULL CHECK (players BETWEEN 1 AND 8),
    status TEXT NOT NULL CHECK (status IN ('draft', 'ready', 'archived'))
);
CREATE TABLE rounds (
    competition_id INTEGER NOT NULL REFERENCES competitions(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    level_id INTEGER NOT NULL REFERENCES levels(id) ON DELETE RESTRICT,
    writing_seconds INTEGER NOT NULL CHECK (writing_seconds BETWEEN 10 AND 7200),
    level_snapshot TEXT NOT NULL,
    PRIMARY KEY (competition_id, ordinal)
);
