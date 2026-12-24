-- Последняя принятая версия отделена от редактируемого черновика.
CREATE TABLE submitted_programs (
    competition_id INTEGER NOT NULL REFERENCES competitions(id) ON DELETE CASCADE,
    contestant_id INTEGER NOT NULL REFERENCES contestants(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    source TEXT NOT NULL,
    saved_ms INTEGER NOT NULL,
    PRIMARY KEY (competition_id, contestant_id)
);
INSERT INTO submitted_programs (competition_id, contestant_id, revision, source, saved_ms)
SELECT d.competition_id, d.contestant_id, d.revision, d.source, d.saved_ms
FROM drafts d JOIN live_events e ON d.competition_id=e.competition_id
WHERE e.phase='writing' AND e.ordinal=d.ordinal AND d.ready=1;
