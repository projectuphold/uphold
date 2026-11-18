use chrono::Utc;
use log::info;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uphold_core::error::{Result, UpholdError};
use uphold_core::models::{Album, Artist, Playlist, Track};

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let conn = Connection::open(path).map_err(|e| UpholdError::Database(e.to_string()))?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        db.seed_defaults_if_empty()?;
        Ok(db)
    }

    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().map_err(|e| UpholdError::Database(e.to_string()))?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        db.seed_defaults_if_empty()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS tracks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT,
                duration REAL NOT NULL DEFAULT 0.0,
                artwork_url TEXT,
                stream_url TEXT,
                local_path TEXT,
                is_local INTEGER NOT NULL DEFAULT 0,
                liked INTEGER NOT NULL DEFAULT 0,
                play_count INTEGER NOT NULL DEFAULT 0,
                source TEXT NOT NULL DEFAULT 'ytdlp',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS albums (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                year INTEGER,
                artwork_url TEXT,
                track_count INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS artists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                image_url TEXT,
                bio TEXT,
                is_followed INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT,
                artwork_url TEXT,
                pinned INTEGER NOT NULL DEFAULT 0,
                favorited INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id TEXT NOT NULL,
                track_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, track_id),
                FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
                FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS listening_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_id TEXT NOT NULL,
                played_at TEXT NOT NULL,
                FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist);
            CREATE INDEX IF NOT EXISTS idx_tracks_title ON tracks(title);
            CREATE INDEX IF NOT EXISTS idx_tracks_liked ON tracks(liked);
            CREATE INDEX IF NOT EXISTS idx_history_played_at ON listening_history(played_at DESC);
            "#,
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;

        let _ = conn.execute("ALTER TABLE playlists ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE playlists ADD COLUMN favorited INTEGER NOT NULL DEFAULT 0", []);

        info!("Database schema initialized");
        Ok(())
    }

    pub fn upsert_track(&self, track: &Track) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            r#"
            INSERT INTO tracks (id, title, artist, album, duration, artwork_url, stream_url, local_path, is_local, liked, play_count, source, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
            ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                artist = excluded.artist,
                album = excluded.album,
                duration = excluded.duration,
                artwork_url = coalesce(excluded.artwork_url, tracks.artwork_url),
                stream_url = coalesce(excluded.stream_url, tracks.stream_url),
                local_path = coalesce(excluded.local_path, tracks.local_path),
                is_local = MAX(excluded.is_local, tracks.is_local),
                source = excluded.source;
            "#,
            params![
                track.id,
                track.title,
                track.artist,
                track.album,
                track.duration,
                track.artwork_url,
                track.stream_url,
                track.local_path,
                if track.is_local { 1 } else { 0 },
                if track.liked { 1 } else { 0 },
                track.play_count,
                track.source,
                now
            ],
        ).map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn get_track(&self, id: &str) -> Result<Option<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id, title, artist, album, duration, artwork_url, stream_url, local_path, is_local, liked, play_count, source FROM tracks WHERE id = ?1")
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let res = stmt
            .query_row(params![id], |row| {
                Ok(Track {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    album: row.get(3)?,
                    duration: row.get(4)?,
                    artwork_url: row.get(5)?,
                    stream_url: row.get(6)?,
                    local_path: row.get(7)?,
                    is_local: row.get::<_, i32>(8)? != 0,
                    liked: row.get::<_, i32>(9)? != 0,
                    play_count: row.get(10)?,
                    source: row.get(11)?,
                })
            })
            .optional()
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        Ok(res)
    }

    pub fn get_all_tracks(&self) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id, title, artist, album, duration, artwork_url, stream_url, local_path, is_local, liked, play_count, source FROM tracks ORDER BY title ASC")
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                Ok(Track {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    album: row.get(3)?,
                    duration: row.get(4)?,
                    artwork_url: row.get(5)?,
                    stream_url: row.get(6)?,
                    local_path: row.get(7)?,
                    is_local: row.get::<_, i32>(8)? != 0,
                    liked: row.get::<_, i32>(9)? != 0,
                    play_count: row.get(10)?,
                    source: row.get(11)?,
                })
            })
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut tracks = Vec::new();
        for r in rows {
            tracks.push(r.map_err(|e| UpholdError::Database(e.to_string()))?);
        }
        Ok(tracks)
    }

    pub fn get_liked_tracks(&self) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id, title, artist, album, duration, artwork_url, stream_url, local_path, is_local, liked, play_count, source FROM tracks WHERE liked = 1 ORDER BY title ASC")
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                Ok(Track {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    album: row.get(3)?,
                    duration: row.get(4)?,
                    artwork_url: row.get(5)?,
                    stream_url: row.get(6)?,
                    local_path: row.get(7)?,
                    is_local: row.get::<_, i32>(8)? != 0,
                    liked: row.get::<_, i32>(9)? != 0,
                    play_count: row.get(10)?,
                    source: row.get(11)?,
                })
            })
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut tracks = Vec::new();
        for r in rows {
            tracks.push(r.map_err(|e| UpholdError::Database(e.to_string()))?);
        }
        Ok(tracks)
    }

    pub fn set_track_liked(&self, track_id: &str, liked: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE tracks SET liked = ?1 WHERE id = ?2",
            params![if liked { 1 } else { 0 }, track_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn record_play(&self, track_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE tracks SET play_count = play_count + 1 WHERE id = ?1",
            params![track_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;

        conn.execute(
            "INSERT INTO listening_history (track_id, played_at) VALUES (?1, ?2)",
            params![track_id, now],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;

        Ok(())
    }

    pub fn get_recently_played(&self, limit: usize) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                r#"
                SELECT t.id, t.title, t.artist, t.album, t.duration, t.artwork_url, t.stream_url, t.local_path, t.is_local, t.liked, t.play_count, t.source
                FROM tracks t
                INNER JOIN (
                    SELECT track_id, MAX(played_at) as latest_played
                    FROM listening_history
                    GROUP BY track_id
                ) h ON t.id = h.track_id
                ORDER BY h.latest_played DESC
                LIMIT ?1
                "#,
            )
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(Track {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    album: row.get(3)?,
                    duration: row.get(4)?,
                    artwork_url: row.get(5)?,
                    stream_url: row.get(6)?,
                    local_path: row.get(7)?,
                    is_local: row.get::<_, i32>(8)? != 0,
                    liked: row.get::<_, i32>(9)? != 0,
                    play_count: row.get(10)?,
                    source: row.get(11)?,
                })
            })
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut tracks = Vec::new();
        for r in rows {
            tracks.push(r.map_err(|e| UpholdError::Database(e.to_string()))?);
        }
        Ok(tracks)
    }

    pub fn create_playlist(&self, title: &str, description: Option<&str>) -> Result<Playlist> {
        let id = format!("pl-{}", uuid::Uuid::new_v4().simple());
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO playlists (id, title, description, artwork_url, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, title, description, Option::<String>::None, now, now],
        ).map_err(|e| UpholdError::Database(e.to_string()))?;

        Ok(Playlist {
            id,
            title: title.to_string(),
            description: description.map(|s| s.to_string()),
            artwork_url: None,
            tracks: Vec::new(),
            pinned: false,
            favorited: false,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn upsert_cloud_playlist(&self, id: &str, title: &str, artwork_url: Option<&str>) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO playlists (id, title, description, artwork_url, created_at, updated_at)
             VALUES (?1, ?2, NULL, ?3, ?4, ?4)
             ON CONFLICT(id) DO UPDATE SET title = excluded.title, artwork_url = COALESCE(excluded.artwork_url, playlists.artwork_url), updated_at = excluded.updated_at",
            params![id, title, artwork_url, now],
        ).map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn set_playlist_flags(&self, playlist_id: &str, pinned: bool, favorited: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE playlists SET pinned = ?1, favorited = ?2 WHERE id = ?3",
            params![if pinned { 1 } else { 0 }, if favorited { 1 } else { 0 }, playlist_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn toggle_playlist_pinned(&self, playlist_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let cur: i64 = conn
            .query_row("SELECT pinned FROM playlists WHERE id = ?1", params![playlist_id], |r| r.get(0))
            .unwrap_or(0);
        let next = if cur != 0 { 0 } else { 1 };
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE playlists SET pinned = ?1, updated_at = ?2 WHERE id = ?3",
            params![next, now, playlist_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(next != 0)
    }

    pub fn toggle_playlist_favorited(&self, playlist_id: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let cur: i64 = conn
            .query_row("SELECT favorited FROM playlists WHERE id = ?1", params![playlist_id], |r| r.get(0))
            .unwrap_or(0);
        let next = if cur != 0 { 0 } else { 1 };
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE playlists SET favorited = ?1, updated_at = ?2 WHERE id = ?3",
            params![next, now, playlist_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(next != 0)
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM playlist_tracks WHERE playlist_id = ?1", params![playlist_id])
            .map_err(|e| UpholdError::Database(e.to_string()))?;
        conn.execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])
            .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn update_playlist_artwork(&self, playlist_id: &str, artwork_url: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE playlists SET artwork_url = ?1 WHERE id = ?2",
            params![artwork_url, playlist_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn rename_playlist(&self, playlist_id: &str, new_title: &str) -> Result<()> {
        let trimmed = new_title.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE playlists SET title = ?1, updated_at = ?2 WHERE id = ?3",
            params![trimmed, now, playlist_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn get_playlists(&self) -> Result<Vec<Playlist>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id, title, description, artwork_url, pinned, favorited, created_at, updated_at FROM playlists ORDER BY pinned DESC, favorited DESC, created_at DESC")
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                let pinned_i: i64 = row.get(4)?;
                let fav_i: i64 = row.get(5)?;
                Ok(Playlist {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    description: row.get(2)?,
                    artwork_url: row.get(3)?,
                    tracks: Vec::new(),
                    pinned: pinned_i != 0,
                    favorited: fav_i != 0,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            })
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut list = Vec::new();
        for r in rows {
            let mut pl = r.map_err(|e| UpholdError::Database(e.to_string()))?;
            pl.tracks = self.get_playlist_tracks_internal(&conn, &pl.id)?;
            list.push(pl);
        }
        Ok(list)
    }

    fn get_playlist_tracks_internal(&self, conn: &Connection, playlist_id: &str) -> Result<Vec<Track>> {
        let mut stmt = conn
            .prepare(
                r#"
                SELECT t.id, t.title, t.artist, t.album, t.duration, t.artwork_url, t.stream_url, t.local_path, t.is_local, t.liked, t.play_count, t.source
                FROM tracks t
                INNER JOIN playlist_tracks pt ON t.id = pt.track_id
                WHERE pt.playlist_id = ?1
                ORDER BY pt.position ASC
                "#,
            )
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let rows = stmt
            .query_map(params![playlist_id], |row| {
                Ok(Track {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    album: row.get(3)?,
                    duration: row.get(4)?,
                    artwork_url: row.get(5)?,
                    stream_url: row.get(6)?,
                    local_path: row.get(7)?,
                    is_local: row.get::<_, i32>(8)? != 0,
                    liked: row.get::<_, i32>(9)? != 0,
                    play_count: row.get(10)?,
                    source: row.get(11)?,
                })
            })
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut tracks = Vec::new();
        for r in rows {
            tracks.push(r.map_err(|e| UpholdError::Database(e.to_string()))?);
        }
        Ok(tracks)
    }

    pub fn get_playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Track>> {
        let conn = self.conn.lock().unwrap();
        self.get_playlist_tracks_internal(&conn, playlist_id)
    }

    pub fn add_track_to_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let pos: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )
            .unwrap_or(0);

        conn.execute(
            "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
            params![playlist_id, track_id, pos],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn replace_playlist_tracks(&self, playlist_id: &str, track_ids: &[String]) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        for (idx, tid) in track_ids.iter().enumerate() {
            conn.execute(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
                params![playlist_id, tid, idx as i64],
            )
            .map_err(|e| UpholdError::Database(e.to_string()))?;
        }
        Ok(())
    }

    pub fn search(&self, query: &str) -> Result<(Vec<Track>, Vec<Artist>, Vec<Album>)> {
        let q = format!("%{}%", query.trim().to_lowercase());
        let conn = self.conn.lock().unwrap();

        let mut track_stmt = conn
            .prepare(
                r#"
                SELECT id, title, artist, album, duration, artwork_url, stream_url, local_path, is_local, liked, play_count, source
                FROM tracks
                WHERE LOWER(title) LIKE ?1 OR LOWER(artist) LIKE ?1 OR LOWER(coalesce(album, '')) LIKE ?1
                ORDER BY play_count DESC
                LIMIT 20
                "#,
            )
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let track_rows = track_stmt
            .query_map(params![q], |row| {
                Ok(Track {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    album: row.get(3)?,
                    duration: row.get(4)?,
                    artwork_url: row.get(5)?,
                    stream_url: row.get(6)?,
                    local_path: row.get(7)?,
                    is_local: row.get::<_, i32>(8)? != 0,
                    liked: row.get::<_, i32>(9)? != 0,
                    play_count: row.get(10)?,
                    source: row.get(11)?,
                })
            })
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut tracks = Vec::new();
        for r in track_rows {
            tracks.push(r.map_err(|e| UpholdError::Database(e.to_string()))?);
        }

        let mut artist_stmt = conn
            .prepare(
                r#"
                SELECT DISTINCT artist FROM tracks WHERE LOWER(artist) LIKE ?1
                UNION
                SELECT name FROM artists WHERE LOWER(name) LIKE ?1
                LIMIT 5
                "#,
            )
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let artist_rows = artist_stmt
            .query_map(params![q], |r| r.get::<_, String>(0))
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut artists = Vec::new();
        for a in artist_rows {
            let name = a.map_err(|e| UpholdError::Database(e.to_string()))?;
            let artist_tracks: Vec<Track> = tracks.iter().filter(|t| t.artist == name).cloned().collect();
            artists.push(Artist {
                id: format!("art-{}", name.to_lowercase().replace(' ', "-")),
                name: name.clone(),
                image_url: artist_tracks.first().and_then(|t| t.artwork_url.clone()),
                bio: Some(format!("Verified Artist on UPHOLD Studio")),
                top_tracks: artist_tracks,
                albums: Vec::new(),
                is_followed: false,
            });
        }

        let mut album_stmt = conn
            .prepare(
                r#"
                SELECT DISTINCT album, artist FROM tracks
                WHERE album IS NOT NULL AND (LOWER(album) LIKE ?1 OR LOWER(artist) LIKE ?1)
                LIMIT 6
                "#,
            )
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let album_rows = album_stmt
            .query_map(params![q], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut albums = Vec::new();
        for alb in album_rows {
            let (album_title, artist_name) = alb.map_err(|e| UpholdError::Database(e.to_string()))?;
            let alb_tracks: Vec<Track> = tracks.iter().filter(|t| t.album.as_deref() == Some(&album_title)).cloned().collect();
            let art = alb_tracks.first().and_then(|t| t.artwork_url.clone());
            albums.push(Album {
                id: format!("alb-{}", album_title.to_lowercase().replace(' ', "-")),
                title: album_title,
                artist: artist_name,
                year: Some(2023),
                artwork_url: art,
                track_count: alb_tracks.len(),
                tracks: alb_tracks,
            });
        }

        Ok((tracks, artists, albums))
    }

    fn seed_defaults_if_empty(&self) -> Result<()> {
        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_database_crud() {
        let db = Database::in_memory().unwrap();
        let track = Track::new("t1", "Let It Happen", "Tame Impala");
        db.upsert_track(&track).unwrap();

        let fetched = db.get_track("t1").unwrap().unwrap();
        assert_eq!(fetched.title, "Let It Happen");
        assert_eq!(fetched.artist, "Tame Impala");

        db.set_track_liked("t1", true).unwrap();
        let liked = db.get_liked_tracks().unwrap();
        assert!(liked.iter().any(|t| t.id == "t1"));
    }
}
