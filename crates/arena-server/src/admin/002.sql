CREATE TABLE live_events (
    competition_id INTEGER PRIMARY KEY REFERENCES competitions(id) ON DELETE CASCADE,
    phase TEXT NOT NULL CHECK (phase IN ('lobby','writing','frozen','countdown','match','results','finished')),
    ordinal INTEGER NOT NULL DEFAULT -1,
    deadline_ms INTEGER,
    paused_ms INTEGER,
    interrupted INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE contestants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    competition_id INTEGER NOT NULL REFERENCES live_events(competition_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    token TEXT UNIQUE NOT NULL,
    excluded INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX contestant_active_name ON contestants(competition_id,name_key) WHERE excluded=0;
CREATE TABLE drafts (
    competition_id INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    contestant_id INTEGER NOT NULL REFERENCES contestants(id),
    revision INTEGER NOT NULL,
    source TEXT NOT NULL,
    saved_ms INTEGER NOT NULL,
    ready INTEGER NOT NULL,
    check_error TEXT,
    PRIMARY KEY (competition_id,ordinal,contestant_id),
    FOREIGN KEY (competition_id,ordinal) REFERENCES rounds(competition_id,ordinal)
);
CREATE TABLE frozen_programs (
    competition_id INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    contestant_id INTEGER NOT NULL REFERENCES contestants(id),
    revision INTEGER,
    source TEXT,
    status TEXT NOT NULL,
    error TEXT,
    PRIMARY KEY (competition_id,ordinal,contestant_id),
    FOREIGN KEY (competition_id,ordinal) REFERENCES rounds(competition_id,ordinal)
);
CREATE TABLE round_results (
    competition_id INTEGER NOT NULL,
    ordinal INTEGER NOT NULL,
    contestant_id INTEGER NOT NULL,
    place INTEGER,
    score INTEGER NOT NULL,
    length INTEGER NOT NULL,
    food INTEGER NOT NULL,
    steps INTEGER NOT NULL,
    reason TEXT NOT NULL,
    algorithm_error INTEGER NOT NULL,
    winner INTEGER NOT NULL,
    PRIMARY KEY (competition_id,ordinal,contestant_id),
    FOREIGN KEY (competition_id,ordinal,contestant_id) REFERENCES frozen_programs(competition_id,ordinal,contestant_id)
);
CREATE INDEX live_event_phase ON live_events(phase,deadline_ms);
