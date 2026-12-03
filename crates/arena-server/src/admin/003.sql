CREATE TABLE competitions_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT UNIQUE NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    players INTEGER NOT NULL CHECK (players BETWEEN 1 AND 30),
    status TEXT NOT NULL CHECK (status IN ('draft', 'ready', 'archived')),
    created_ms INTEGER DEFAULT (unixepoch() * 1000),
    finished_ms INTEGER
);
INSERT INTO competitions_new(id,code,title,description,players,status,created_ms)
SELECT id,code,title,description,players,status,NULL FROM competitions;
DROP TABLE competitions;
ALTER TABLE competitions_new RENAME TO competitions;
