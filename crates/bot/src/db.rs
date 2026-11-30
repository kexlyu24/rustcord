//! SQLite storage: plays, listening time, server playlists (spec §8).
//! Runtime queries only, so building never needs a DATABASE_URL.

use crate::queue::{Source, Track};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;

pub type Db = SqlitePool;
type Result<T> = std::result::Result<T, sqlx::Error>;

/// u64 Discord ids round-trip through i64 without losing bits.
fn sid(id: u64) -> i64 {
    id as i64
}
fn uid(id: i64) -> u64 {
    id as u64
}

pub async fn open(path: &str) -> Result<Db> {
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

#[cfg(test)]
pub async fn open_memory() -> Db {
    use std::str::FromStr;
    let opts = SqliteConnectOptions::from_str("sqlite::memory:")
        .unwrap()
        .foreign_keys(true);
    // one connection: every in-memory connection is its own database
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    pool
}

fn source_key(t: &Track) -> (&'static str, &str) {
    match &t.source {
        Source::Youtube(id) => ("youtube", id),
        Source::Spotify { query } => ("spotify", query),
    }
}

pub async fn upsert_track(db: &Db, t: &Track) -> Result<i64> {
    let (source, source_id) = source_key(t);
    sqlx::query(
        "INSERT INTO tracks (source, source_id, title, artist, duration_secs, thumbnail)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (source, source_id) DO UPDATE SET
           title = excluded.title, artist = excluded.artist,
           duration_secs = excluded.duration_secs, thumbnail = excluded.thumbnail
         RETURNING id",
    )
    .bind(source)
    .bind(source_id)
    .bind(&t.title)
    .bind(&t.artist)
    .bind(t.duration_secs.map(|d| d as i64))
    .bind(&t.thumbnail)
    .fetch_one(db)
    .await?
    .try_get(0)
}

pub async fn record_play(db: &Db, track_id: i64, requester: u64, started_at: i64) -> Result<i64> {
    sqlx::query(
        "INSERT INTO plays (track_id, requester_id, started_at) VALUES (?, ?, ?) RETURNING id",
    )
    .bind(track_id)
    .bind(sid(requester))
    .bind(started_at)
    .fetch_one(db)
    .await?
    .try_get(0)
}

pub async fn end_play(
    db: &Db,
    play_id: i64,
    ended_at: i64,
    skipped: bool,
    listens: &HashMap<u64, u64>,
) -> Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE plays SET ended_at = ?, skipped = ? WHERE id = ?")
        .bind(ended_at)
        .bind(skipped)
        .bind(play_id)
        .execute(&mut *tx)
        .await?;
    for (user, secs) in listens {
        sqlx::query("INSERT OR REPLACE INTO listens (play_id, user_id, seconds) VALUES (?, ?, ?)")
            .bind(play_id)
            .bind(sid(*user))
            .bind(*secs as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

pub struct HistoryRow {
    pub title: String,
    pub artist: String,
    pub requester: u64,
    pub started_at: i64,
}

pub async fn history(db: &Db, limit: i64) -> Result<Vec<HistoryRow>> {
    let rows = sqlx::query(
        "SELECT t.title, t.artist, p.requester_id, p.started_at
         FROM plays p JOIN tracks t ON t.id = p.track_id
         ORDER BY p.started_at DESC, p.id DESC LIMIT ?",
    )
    .bind(limit)
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| {
            Ok(HistoryRow {
                title: r.try_get(0)?,
                artist: r.try_get(1)?,
                requester: uid(r.try_get(2)?),
                started_at: r.try_get(3)?,
            })
        })
        .collect()
}

#[derive(Debug, Default, PartialEq)]
pub struct UserStats {
    pub requests: i64,
    pub listen_secs: i64,
    /// (name, times requested)
    pub top_artist: Option<(String, i64)>,
    pub top_track: Option<(String, i64)>,
    /// Rank by listening time; `None` when the person has none.
    pub rank: Option<i64>,
    pub ranked_users: i64,
}

/// `since` = unix seconds, `None` = all time.
pub async fn user_stats(db: &Db, user: u64, since: Option<i64>) -> Result<UserStats> {
    let since = since.unwrap_or(i64::MIN);
    let user = sid(user);
    let requests: i64 =
        sqlx::query("SELECT COUNT(*) FROM plays WHERE requester_id = ? AND started_at >= ?")
            .bind(user)
            .bind(since)
            .fetch_one(db)
            .await?
            .try_get(0)?;
    let per_user = "SELECT l.user_id AS u, SUM(l.seconds) AS s FROM listens l
                    JOIN plays p ON p.id = l.play_id WHERE p.started_at >= ?1 GROUP BY l.user_id";
    let listen_secs: i64 = sqlx::query(&format!(
        "SELECT COALESCE((SELECT s FROM ({per_user}) WHERE u = ?2), 0)"
    ))
    .bind(since)
    .bind(user)
    .fetch_one(db)
    .await?
    .try_get(0)?;
    let top = |col: &'static str| {
        format!(
            "SELECT t.{col}, COUNT(*) AS n FROM plays p JOIN tracks t ON t.id = p.track_id
             WHERE p.requester_id = ? AND p.started_at >= ? AND t.{col} != ''
             GROUP BY t.{col} ORDER BY n DESC, MAX(p.started_at) DESC LIMIT 1"
        )
    };
    let mut best = Vec::new();
    for col in ["artist", "title"] {
        let row = sqlx::query(&top(col))
            .bind(user)
            .bind(since)
            .fetch_optional(db)
            .await?;
        best.push(match row {
            Some(r) => Some((r.try_get(0)?, r.try_get(1)?)),
            None => None,
        });
    }
    let ranked_users: i64 = sqlx::query(&format!("SELECT COUNT(*) FROM ({per_user})"))
        .bind(since)
        .fetch_one(db)
        .await?
        .try_get(0)?;
    let rank = if listen_secs > 0 {
        let above: i64 = sqlx::query(&format!("SELECT COUNT(*) FROM ({per_user}) WHERE s > ?2"))
            .bind(since)
            .bind(listen_secs)
            .fetch_one(db)
            .await?
            .try_get(0)?;
        Some(above + 1)
    } else {
        None
    };
    let top_track = best.pop().flatten();
    let top_artist = best.pop().flatten();
    Ok(UserStats {
        requests,
        listen_secs,
        top_artist,
        top_track,
        rank,
        ranked_users,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, poise::ChoiceParameter)]
pub enum TopKind {
    #[name = "waktu dengerin"]
    Listening,
    #[name = "jumlah request"]
    Requests,
}

/// (user, value) best first; value = seconds or request count.
pub async fn top(
    db: &Db,
    since: Option<i64>,
    kind: TopKind,
    limit: i64,
) -> Result<Vec<(u64, i64)>> {
    let sql = match kind {
        TopKind::Requests => {
            "SELECT requester_id, COUNT(*) AS v FROM plays WHERE started_at >= ?
             GROUP BY requester_id ORDER BY v DESC, requester_id LIMIT ?"
        }
        TopKind::Listening => {
            "SELECT l.user_id, SUM(l.seconds) AS v FROM listens l JOIN plays p ON p.id = l.play_id
             WHERE p.started_at >= ? GROUP BY l.user_id ORDER BY v DESC, l.user_id LIMIT ?"
        }
    };
    let rows = sqlx::query(sql)
        .bind(since.unwrap_or(i64::MIN))
        .bind(limit)
        .fetch_all(db)
        .await?;
    rows.iter()
        .map(|r| Ok((uid(r.try_get(0)?), r.try_get(1)?)))
        .collect()
}

#[derive(Debug)]
pub enum PlaylistError {
    Exists,
    Db(sqlx::Error),
}

impl From<sqlx::Error> for PlaylistError {
    fn from(e: sqlx::Error) -> Self {
        PlaylistError::Db(e)
    }
}

pub async fn playlist_save(
    db: &Db,
    name: &str,
    creator: u64,
    tracks: &[Track],
    now: i64,
) -> std::result::Result<(), PlaylistError> {
    let mut tx = db.begin().await?;
    let inserted = sqlx::query(
        "INSERT INTO playlists (name, creator_id, created_at) VALUES (?, ?, ?)
         ON CONFLICT (name) DO NOTHING RETURNING id",
    )
    .bind(name.trim())
    .bind(sid(creator))
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = inserted else {
        return Err(PlaylistError::Exists);
    };
    let playlist_id: i64 = row.try_get(0)?;
    for (pos, t) in tracks.iter().enumerate() {
        let (source, source_id) = source_key(t);
        let track_id: i64 = sqlx::query(
            "INSERT INTO tracks (source, source_id, title, artist, duration_secs, thumbnail)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (source, source_id) DO UPDATE SET title = excluded.title
             RETURNING id",
        )
        .bind(source)
        .bind(source_id)
        .bind(&t.title)
        .bind(&t.artist)
        .bind(t.duration_secs.map(|d| d as i64))
        .bind(&t.thumbnail)
        .fetch_one(&mut *tx)
        .await?
        .try_get(0)?;
        sqlx::query(
            "INSERT INTO playlist_items (playlist_id, position, track_id) VALUES (?, ?, ?)",
        )
        .bind(playlist_id)
        .bind(pos as i64)
        .bind(track_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub struct Playlist {
    pub name: String,
    pub creator: u64,
    pub tracks: Vec<Track>,
}

pub async fn playlist_get(db: &Db, name: &str) -> Result<Option<Playlist>> {
    let Some(head) = sqlx::query("SELECT id, name, creator_id FROM playlists WHERE name = ?")
        .bind(name.trim())
        .fetch_optional(db)
        .await?
    else {
        return Ok(None);
    };
    let id: i64 = head.try_get(0)?;
    let rows = sqlx::query(
        "SELECT t.source, t.source_id, t.title, t.artist, t.duration_secs, t.thumbnail
         FROM playlist_items i JOIN tracks t ON t.id = i.track_id
         WHERE i.playlist_id = ? ORDER BY i.position",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    let tracks = rows
        .iter()
        .map(|r| {
            let source: String = r.try_get(0)?;
            let source_id: String = r.try_get(1)?;
            Ok(Track {
                title: r.try_get(2)?,
                artist: r.try_get(3)?,
                duration_secs: r.try_get::<Option<i64>, _>(4)?.map(|d| d as u64),
                thumbnail: r.try_get(5)?,
                source: if source == "spotify" {
                    Source::Spotify { query: source_id }
                } else {
                    Source::Youtube(source_id)
                },
            })
        })
        .collect::<Result<_>>()?;
    Ok(Some(Playlist {
        name: head.try_get(1)?,
        creator: uid(head.try_get(2)?),
        tracks,
    }))
}

/// (name, song count), alphabetical.
pub async fn playlist_list(db: &Db) -> Result<Vec<(String, i64)>> {
    let rows = sqlx::query(
        "SELECT p.name, COUNT(i.position) FROM playlists p
         LEFT JOIN playlist_items i ON i.playlist_id = p.id
         GROUP BY p.id ORDER BY p.name COLLATE NOCASE",
    )
    .fetch_all(db)
    .await?;
    rows.iter()
        .map(|r| Ok((r.try_get(0)?, r.try_get(1)?)))
        .collect()
}

pub async fn playlist_delete(db: &Db, name: &str) -> Result<bool> {
    let r = sqlx::query("DELETE FROM playlists WHERE name = ?")
        .bind(name.trim())
        .execute(db)
        .await?;
    Ok(r.rows_affected() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::track;

    async fn play(db: &Db, title: &str, artist: &str, who: u64, at: i64, listens: &[(u64, u64)]) {
        let mut t = track(title);
        t.artist = artist.into();
        let tid = upsert_track(db, &t).await.unwrap();
        let pid = record_play(db, tid, who, at).await.unwrap();
        end_play(db, pid, at + 180, false, &listens.iter().copied().collect())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn stats_count_requests_and_listening() {
        let db = open_memory().await;
        play(&db, "Untungnya", "Bernadya", 1, 100, &[(1, 180), (2, 60)]).await;
        play(&db, "Kini Mereka Tahu", "Bernadya", 1, 200, &[(2, 170)]).await;
        play(&db, "Untungnya", "Bernadya", 1, 300, &[]).await;
        play(&db, "Lemon", "Kenshi Yonezu", 2, 400, &[(1, 30)]).await;

        let s = user_stats(&db, 1, None).await.unwrap();
        assert_eq!(s.requests, 3);
        assert_eq!(s.listen_secs, 210);
        assert_eq!(s.top_artist, Some(("Bernadya".into(), 3)));
        assert_eq!(s.top_track, Some(("Untungnya".into(), 2)));
        assert_eq!(s.rank, Some(2), "user 2 listened 230s");
        assert_eq!(s.ranked_users, 2);

        let nobody = user_stats(&db, 99, None).await.unwrap();
        assert_eq!(nobody.requests, 0);
        assert_eq!(nobody.rank, None);
        assert_eq!(nobody.top_artist, None);
    }

    #[tokio::test]
    async fn top_orders_by_kind() {
        let db = open_memory().await;
        play(&db, "a", "x", 1, 100, &[(2, 500), (1, 10)]).await;
        play(&db, "b", "x", 1, 200, &[]).await;
        play(&db, "c", "x", 3, 300, &[(3, 50)]).await;
        assert_eq!(
            top(&db, None, TopKind::Requests, 10).await.unwrap(),
            [(1, 2), (3, 1)]
        );
        assert_eq!(
            top(&db, None, TopKind::Listening, 10).await.unwrap(),
            [(2, 500), (3, 50), (1, 10)]
        );
        assert_eq!(
            top(&db, None, TopKind::Listening, 1).await.unwrap().len(),
            1
        );
    }

    #[tokio::test]
    async fn since_filters_old_plays() {
        let db = open_memory().await;
        play(&db, "old", "x", 1, 100, &[(1, 100)]).await;
        play(&db, "new", "x", 1, 1000, &[(1, 5)]).await;
        let s = user_stats(&db, 1, Some(500)).await.unwrap();
        assert_eq!((s.requests, s.listen_secs), (1, 5));
        assert_eq!(
            top(&db, Some(500), TopKind::Requests, 10).await.unwrap(),
            [(1, 1)]
        );
    }

    #[tokio::test]
    async fn big_discord_ids_round_trip() {
        let db = open_memory().await;
        let id = u64::MAX - 7;
        play(&db, "a", "x", id, 100, &[(id, 9)]).await;
        assert_eq!(
            top(&db, None, TopKind::Listening, 1).await.unwrap(),
            [(id, 9)]
        );
        assert_eq!(history(&db, 1).await.unwrap()[0].requester, id);
    }

    #[tokio::test]
    async fn history_newest_first() {
        let db = open_memory().await;
        play(&db, "first", "x", 1, 100, &[]).await;
        play(&db, "second", "x", 2, 200, &[]).await;
        let h = history(&db, 20).await.unwrap();
        assert_eq!(
            h.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
            ["second", "first"]
        );
        assert_eq!(h[0].requester, 2);
    }

    #[tokio::test]
    async fn playlist_names_case_insensitive() {
        let db = open_memory().await;
        let mut spot = track("Untungnya");
        spot.source = Source::Spotify {
            query: "Bernadya - Untungnya".into(),
        };
        playlist_save(&db, "Chill", 7, &[track("a"), spot.clone()], 1)
            .await
            .unwrap();
        assert!(matches!(
            playlist_save(&db, "chill", 8, &[], 2).await,
            Err(PlaylistError::Exists)
        ));
        let p = playlist_get(&db, "CHILL").await.unwrap().unwrap();
        assert_eq!(p.name, "Chill");
        assert_eq!(p.creator, 7);
        assert_eq!(p.tracks.len(), 2);
        assert_eq!(p.tracks[1].source, spot.source);
        assert_eq!(
            playlist_list(&db).await.unwrap(),
            [("Chill".to_string(), 2)]
        );
        assert!(playlist_delete(&db, "chill").await.unwrap());
        assert!(playlist_get(&db, "chill").await.unwrap().is_none());
        assert!(!playlist_delete(&db, "chill").await.unwrap());
    }
}
