CREATE TABLE music_index_revisions (
    library TEXT PRIMARY KEY,
    revision INTEGER NOT NULL
);

INSERT INTO music_index_revisions (library, revision)
SELECT library, MAX(added_at) * 1000 FROM tracks GROUP BY library;
