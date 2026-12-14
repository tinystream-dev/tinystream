CREATE TABLE playlist_tracks_with_ids (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    track_path  TEXT NOT NULL,
    UNIQUE (playlist_id, position)
);

INSERT INTO playlist_tracks_with_ids (playlist_id, position, track_path)
SELECT playlist_id, position, track_path FROM playlist_tracks;

DROP TABLE playlist_tracks;
ALTER TABLE playlist_tracks_with_ids RENAME TO playlist_tracks;
