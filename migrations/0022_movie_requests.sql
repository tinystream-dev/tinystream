ALTER TABLE requests ADD COLUMN kind TEXT NOT NULL DEFAULT 'show' CHECK (kind IN ('show', 'movie'));
CREATE INDEX requests_by_title ON requests(provider, kind, provider_id, state);

CREATE TABLE movies (
    id          INTEGER PRIMARY KEY,
    library     TEXT NOT NULL,
    path        TEXT NOT NULL,
    provider    TEXT NOT NULL,
    provider_id TEXT NOT NULL,
    title       TEXT NOT NULL,
    year        INTEGER,
    poster      TEXT,
    aliases     TEXT NOT NULL DEFAULT '[]',
    next_search INTEGER NOT NULL,
    UNIQUE (library, provider, provider_id)
);

ALTER TABLE downloads ADD COLUMN movie_id INTEGER REFERENCES movies(id) ON DELETE SET NULL;
CREATE INDEX downloads_by_movie ON downloads(movie_id);
