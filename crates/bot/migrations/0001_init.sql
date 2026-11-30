-- Times are unix seconds, UTC. Discord ids are stored as i64 (bit-cast from u64).
CREATE TABLE tracks (
    id            INTEGER PRIMARY KEY,
    source        TEXT    NOT NULL,          -- 'youtube' | 'spotify'
    source_id     TEXT    NOT NULL,          -- video id, or the search query for spotify
    title         TEXT    NOT NULL,
    artist        TEXT    NOT NULL,
    duration_secs INTEGER,
    thumbnail     TEXT,
    UNIQUE (source, source_id)
);

CREATE TABLE plays (
    id           INTEGER PRIMARY KEY,
    track_id     INTEGER NOT NULL REFERENCES tracks (id),
    requester_id INTEGER NOT NULL,
    started_at   INTEGER NOT NULL,
    ended_at     INTEGER,
    skipped      INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX plays_started_at ON plays (started_at);
CREATE INDEX plays_requester_id ON plays (requester_id);

CREATE TABLE listens (
    play_id INTEGER NOT NULL REFERENCES plays (id),
    user_id INTEGER NOT NULL,
    seconds INTEGER NOT NULL,
    PRIMARY KEY (play_id, user_id)
);

CREATE TABLE playlists (
    id         INTEGER PRIMARY KEY,
    name       TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    creator_id INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE playlist_items (
    playlist_id INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    track_id    INTEGER NOT NULL REFERENCES tracks (id),
    PRIMARY KEY (playlist_id, position)
);
