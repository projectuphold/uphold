pub mod encore;

use chrono::{DateTime, Datelike, Local, NaiveDate, Timelike, Utc};
use log::info;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uphold_core::error::{Result, UpholdError};
use uphold_core::models::{Album, Artist, Playlist, Track};

#[derive(Debug, Clone, Default)]
pub struct ListeningStats {
    pub total_plays: u64,
    pub total_minutes: f64,
    pub total_hours: f64,
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub top_tracks: Vec<Track>,
    pub top_artists: Vec<(String, u64, f64)>,
    pub top_albums: Vec<(String, String, u64, f64, Option<String>)>,
    pub liked_count: usize,
    pub library_tracks_count: usize,
    pub playlist_count: usize,
    pub avg_track_duration_sec: f64,
    pub top_artist_share_pct: f32,
    pub avg_plays_per_track: f32,
    pub peak_hour: Option<u8>,
    pub active_days: usize,
    pub current_streak_days: usize,
    pub most_active_weekday: Option<String>,
    pub plays_last_7_days: u64,
}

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
        let _ = conn.execute_batch(
            "PRAGMA cache_size = -512; PRAGMA temp_store = FILE; PRAGMA mmap_size = 0;",
        );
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

    pub fn apply_memory_limit_mb(&self, limit_mb: u32) {
        let Ok(conn) = self.conn.lock() else {
            return;
        };
        let (cache_kb, mmap_bytes): (i64, i64) = match limit_mb {
            0 => (-16000, 64 * 1024 * 1024),
            1..=192 => (-2000, 0),
            193..=384 => (-4000, 8 * 1024 * 1024),
            385..=768 => (-8000, 24 * 1024 * 1024),
            _ => (-16000, 64 * 1024 * 1024),
        };
        let _ = conn.execute_batch(&format!(
            "PRAGMA cache_size = {}; PRAGMA mmap_size = {}; PRAGMA shrink_memory;",
            cache_kb, mmap_bytes
        ));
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

            CREATE TABLE IF NOT EXISTS track_lyrics_prefs (
                track_id TEXT PRIMARY KEY,
                lyrics_json TEXT,
                offset_sec REAL NOT NULL DEFAULT 0.0,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS listening_intervals (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                profile_id TEXT NOT NULL DEFAULT 'local',
                instance_id TEXT NOT NULL,
                track_id TEXT NOT NULL,
                track_title TEXT NOT NULL DEFAULT '',
                artist_raw TEXT NOT NULL DEFAULT '',
                album_id TEXT,
                album_title TEXT,
                artwork_url TEXT,
                source TEXT NOT NULL DEFAULT 'local',
                playlist_id TEXT,
                playlist_name TEXT,
                genre TEXT,
                track_duration_sec REAL NOT NULL DEFAULT 0.0,
                started_at_utc TEXT NOT NULL,
                ended_at_utc TEXT NOT NULL,
                listened_sec REAL NOT NULL
            );

            CREATE TABLE IF NOT EXISTS qualified_plays (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                profile_id TEXT NOT NULL DEFAULT 'local',
                instance_id TEXT NOT NULL UNIQUE,
                track_id TEXT NOT NULL,
                track_title TEXT NOT NULL DEFAULT '',
                artist_raw TEXT NOT NULL DEFAULT '',
                album_id TEXT,
                album_title TEXT,
                artwork_url TEXT,
                source TEXT NOT NULL DEFAULT 'local',
                playlist_id TEXT,
                playlist_name TEXT,
                genre TEXT,
                qualified_at_utc TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist);
            CREATE INDEX IF NOT EXISTS idx_tracks_title ON tracks(title);
            CREATE INDEX IF NOT EXISTS idx_tracks_liked ON tracks(liked);
            CREATE INDEX IF NOT EXISTS idx_history_played_at ON listening_history(played_at DESC);
            CREATE INDEX IF NOT EXISTS idx_intervals_profile_start ON listening_intervals(profile_id, started_at_utc);
            CREATE INDEX IF NOT EXISTS idx_qplays_profile_at ON qualified_plays(profile_id, qualified_at_utc);
            "#,
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;

        let _ = conn.execute("ALTER TABLE playlists ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE playlists ADD COLUMN favorited INTEGER NOT NULL DEFAULT 0", []);

        drop(conn);
        let _ = self.deduplicate_local_tracks();

        info!("Database schema initialized");
        Ok(())
    }

    fn normalize_local_path_key(raw: &str) -> String {
        let trimmed = raw.trim();
        let stripped = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
        let slashes = stripped.replace('\\', "/");
        if cfg!(windows) {
            slashes.to_lowercase()
        } else {
            slashes
        }
    }

    pub fn deduplicate_local_tracks(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, local_path, liked, play_count, created_at FROM tracks WHERE is_local = 1 AND local_path IS NOT NULL AND TRIM(local_path) != '' ORDER BY liked DESC, play_count DESC, created_at ASC, id ASC",
            )
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i32>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        let mut groups: std::collections::HashMap<String, Vec<(String, i32, i64)>> =
            std::collections::HashMap::new();
        for row in rows {
            let (id, lp, liked, pc) = row.map_err(|e| UpholdError::Database(e.to_string()))?;
            let key = Self::normalize_local_path_key(&lp);
            if !key.is_empty() {
                groups.entry(key).or_default().push((id, liked, pc));
            }
        }
        drop(stmt);

        let mut removed = 0usize;
        for entries in groups.values() {
            if entries.len() <= 1 {
                continue;
            }
            let keep_id = &entries[0].0;
            let mut max_liked = entries[0].1;
            let mut max_plays = entries[0].2;
            for (dup_id, liked, pc) in &entries[1..] {
                max_liked = max_liked.max(*liked);
                max_plays = max_plays.max(*pc);
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position) SELECT playlist_id, ?1, position FROM playlist_tracks WHERE track_id = ?2",
                    params![keep_id, dup_id],
                );
                let _ = conn.execute("DELETE FROM playlist_tracks WHERE track_id = ?1", params![dup_id]);
                let _ = conn.execute(
                    "UPDATE listening_history SET track_id = ?1 WHERE track_id = ?2",
                    params![keep_id, dup_id],
                );
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO track_lyrics_prefs (track_id, lyrics_json, offset_sec, updated_at) SELECT ?1, lyrics_json, offset_sec, updated_at FROM track_lyrics_prefs WHERE track_id = ?2",
                    params![keep_id, dup_id],
                );
                let _ = conn.execute("DELETE FROM track_lyrics_prefs WHERE track_id = ?1", params![dup_id]);
                if conn.execute("DELETE FROM tracks WHERE id = ?1", params![dup_id]).is_ok() {
                    removed += 1;
                }
            }
            let _ = conn.execute(
                "UPDATE tracks SET liked = ?1, play_count = ?2 WHERE id = ?3",
                params![max_liked, max_plays, keep_id],
            );
        }

        if removed > 0 {
            info!("Removed {} duplicate local track rows", removed);
        }
        Ok(removed)
    }

    pub fn upsert_track(&self, track: &Track) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let mut effective_id = track.id.clone();

        if track.is_local {
            if let Some(ref lp) = track.local_path {
                let target_key = Self::normalize_local_path_key(lp);
                if !target_key.is_empty() {
                    let existing_id: Option<String> = conn
                        .query_row(
                            if cfg!(windows) {
                                "SELECT id FROM tracks WHERE is_local = 1 AND lower(replace(replace(local_path, '\\\\?\\', ''), '\\', '/')) = ?1 LIMIT 1"
                            } else {
                                "SELECT id FROM tracks WHERE is_local = 1 AND replace(local_path, '\\', '/') = ?1 LIMIT 1"
                            },
                            params![target_key],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|e| UpholdError::Database(e.to_string()))?;
                    if let Some(eid) = existing_id {
                        effective_id = eid;
                    }
                }
            }
        }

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
                play_count = MAX(excluded.play_count, tracks.play_count),
                source = excluded.source;
            "#,
            params![
                effective_id,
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

    pub fn record_listening_interval(&self, rec: &encore::PlaybackIntervalRecord) -> Result<()> {
        if rec.listened_sec <= 0.05 {
            return Ok(());
        }
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO listening_intervals (
                profile_id, instance_id, track_id, track_title, artist_raw,
                album_id, album_title, artwork_url, source, playlist_id, playlist_name,
                genre, track_duration_sec, started_at_utc, ended_at_utc, listened_sec
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                rec.profile_id,
                rec.instance_id,
                rec.track_id,
                rec.track_title,
                rec.artist_raw,
                rec.album_id,
                rec.album_title,
                rec.artwork_url,
                rec.source,
                rec.playlist_id,
                rec.playlist_name,
                rec.genre,
                rec.track_duration_sec,
                rec.started_at_utc.to_rfc3339(),
                rec.ended_at_utc.to_rfc3339(),
                rec.listened_sec,
            ],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn record_qualified_play(
        &self,
        rec: &encore::PlaybackIntervalRecord,
        qualified_at_utc: DateTime<Utc>,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let inserted = conn
            .execute(
                "INSERT OR IGNORE INTO qualified_plays (
                    profile_id, instance_id, track_id, track_title, artist_raw,
                    album_id, album_title, artwork_url, source, playlist_id, playlist_name,
                    genre, qualified_at_utc
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    rec.profile_id,
                    rec.instance_id,
                    rec.track_id,
                    rec.track_title,
                    rec.artist_raw,
                    rec.album_id,
                    rec.album_title,
                    rec.artwork_url,
                    rec.source,
                    rec.playlist_id,
                    rec.playlist_name,
                    rec.genre,
                    qualified_at_utc.to_rfc3339(),
                ],
            )
            .map_err(|e| UpholdError::Database(e.to_string()))?;

        if inserted > 0 {
            let _ = conn.execute(
                "UPDATE tracks SET play_count = play_count + 1 WHERE id = ?1",
                params![rec.track_id],
            );
            let _ = conn.execute(
                "INSERT INTO listening_history (track_id, played_at) VALUES (?1, ?2)",
                params![rec.track_id, qualified_at_utc.to_rfc3339()],
            );
        }
        Ok(inserted > 0)
    }

    pub fn get_encore_report(
        &self,
        profile_id: &str,
        requested_year: Option<i32>,
    ) -> Result<encore::EncoreReport> {
        let conn = self.conn.lock().unwrap();
        let local_now = Local::now();
        let offset = *local_now.offset();
        encore::compute_encore_report(&conn, profile_id, requested_year, offset, Utc::now())
            .map_err(UpholdError::Database)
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

    pub fn remove_track_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC")
            .map_err(|e| UpholdError::Database(e.to_string()))?;
        let remaining: Vec<String> = stmt
            .query_map(params![playlist_id], |r| r.get(0))
            .map_err(|e| UpholdError::Database(e.to_string()))?
            .filter_map(|r| r.ok())
            .collect();
        drop(stmt);
        for (idx, tid) in remaining.iter().enumerate() {
            let _ = conn.execute(
                "UPDATE playlist_tracks SET position = ?1 WHERE playlist_id = ?2 AND track_id = ?3",
                params![idx as i64, playlist_id, tid],
            );
        }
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
                monthly_listeners: None,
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

    pub fn get_listening_stats(&self) -> Result<ListeningStats> {
        let all = self.get_all_tracks()?;
        let library_tracks_count = all.len();
        let mut liked_count: usize = 0;
        let mut total_plays: u64 = 0;
        let mut total_seconds: f64 = 0.0;
        let mut unique_tracks: usize = 0;
        let mut artist_map: std::collections::HashMap<String, (u64, f64)> = std::collections::HashMap::new();
        let mut album_map: std::collections::HashMap<(String, String), (u64, f64, Option<String>)> =
            std::collections::HashMap::new();
        let mut played_tracks: Vec<Track> = Vec::new();

        for t in all {
            if t.liked {
                liked_count += 1;
            }
            if t.play_count > 0 {
                let plays = t.play_count as u64;
                let secs = (t.duration.max(30.0)) * (plays as f64);
                total_plays += plays;
                total_seconds += secs;
                unique_tracks += 1;
                let artist_name = if t.artist.trim().is_empty() {
                    "Unknown Artist".to_string()
                } else {
                    t.artist.trim().to_string()
                };
                let entry = artist_map.entry(artist_name.clone()).or_insert((0, 0.0));
                entry.0 += plays;
                entry.1 += secs / 60.0;

                if let Some(alb) = t.album.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    let key = (alb.to_string(), artist_name);
                    let a_entry = album_map.entry(key).or_insert_with(|| (0, 0.0, t.artwork_url.clone()));
                    a_entry.0 += plays;
                    a_entry.1 += secs / 60.0;
                    if a_entry.2.is_none() && t.artwork_url.is_some() {
                        a_entry.2 = t.artwork_url.clone();
                    }
                }

                played_tracks.push(t);
            }
        }

        played_tracks.sort_by(|a, b| b.play_count.cmp(&a.play_count).then_with(|| a.title.cmp(&b.title)));
        played_tracks.truncate(5);

        let unique_artists = artist_map.len();
        let mut top_artists: Vec<(String, u64, f64)> = artist_map
            .into_iter()
            .map(|(name, (plays, mins))| (name, plays, mins))
            .collect();
        top_artists.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| a.0.cmp(&b.0))
        });
        top_artists.truncate(5);

        let mut top_albums: Vec<(String, String, u64, f64, Option<String>)> = album_map
            .into_iter()
            .map(|((alb, art), (plays, mins, cover))| (alb, art, plays, mins, cover))
            .collect();
        top_albums.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| a.0.cmp(&b.0))
        });
        top_albums.truncate(5);

        let (playlist_count, peak_hour, active_days, current_streak_days, most_active_weekday, plays_last_7_days) = {
            let conn = self.conn.lock().unwrap();
            let pl_count: usize = conn
                .query_row("SELECT COUNT(*) FROM playlists", [], |row| row.get::<_, i64>(0))
                .unwrap_or(0)
                .max(0) as usize;

            let mut hour_counts = [0u64; 24];
            let mut weekday_counts = [0u64; 7];
            let mut days_set: std::collections::BTreeSet<NaiveDate> = std::collections::BTreeSet::new();
            let mut recent_7d: u64 = 0;
            let now_local = Local::now();
            let cutoff_7d = now_local.date_naive() - chrono::Duration::days(6);

            if let Ok(mut stmt) = conn.prepare("SELECT played_at FROM listening_history") {
                if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                    for ts in rows.flatten() {
                        if let Ok(dt) = DateTime::parse_from_rfc3339(&ts) {
                            let local_dt = dt.with_timezone(&Local);
                            hour_counts[local_dt.hour() as usize] += 1;
                            weekday_counts[local_dt.weekday().num_days_from_monday() as usize] += 1;
                            let d = local_dt.date_naive();
                            days_set.insert(d);
                            if d >= cutoff_7d {
                                recent_7d += 1;
                            }
                        }
                    }
                }
            }

            let peak_hour = hour_counts
                .iter()
                .enumerate()
                .filter(|(_, &c)| c > 0)
                .max_by_key(|(_, &c)| c)
                .map(|(h, _)| h as u8);

            let weekday_names = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
            let most_active_weekday = weekday_counts
                .iter()
                .enumerate()
                .filter(|(_, &c)| c > 0)
                .max_by_key(|(_, &c)| c)
                .map(|(w, _)| weekday_names[w].to_string());

            let active_days = days_set.len();
            let mut streak = 0usize;
            if !days_set.is_empty() {
                let today = now_local.date_naive();
                let mut cursor = if days_set.contains(&today) {
                    today
                } else if days_set.contains(&(today - chrono::Duration::days(1))) {
                    today - chrono::Duration::days(1)
                } else {
                    *days_set.iter().next_back().unwrap()
                };
                if cursor >= today - chrono::Duration::days(1) {
                    while days_set.contains(&cursor) {
                        streak += 1;
                        cursor -= chrono::Duration::days(1);
                    }
                }
            }

            (pl_count, peak_hour, active_days, streak, most_active_weekday, recent_7d)
        };

        let avg_track_duration_sec = if total_plays > 0 {
            total_seconds / total_plays as f64
        } else {
            0.0
        };
        let top_artist_share_pct = if total_plays > 0 {
            top_artists
                .first()
                .map(|a| (a.1 as f32 / total_plays as f32) * 100.0)
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let avg_plays_per_track = if unique_tracks > 0 {
            total_plays as f32 / unique_tracks as f32
        } else {
            0.0
        };

        Ok(ListeningStats {
            total_plays,
            total_minutes: total_seconds / 60.0,
            total_hours: total_seconds / 3600.0,
            unique_tracks,
            unique_artists,
            top_tracks: played_tracks,
            top_artists,
            top_albums,
            liked_count,
            library_tracks_count,
            playlist_count,
            avg_track_duration_sec,
            top_artist_share_pct,
            avg_plays_per_track,
            peak_hour,
            active_days,
            current_streak_days,
            most_active_weekday,
            plays_last_7_days,
        })
    }

    pub fn save_track_lyrics(&self, track_id: &str, lyrics: &uphold_core::models::LyricsData) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        let json = serde_json::to_string(lyrics)
            .map_err(|e| UpholdError::Serialization(e.to_string()))?;
        conn.execute(
            r#"
            INSERT INTO track_lyrics_prefs (track_id, lyrics_json, offset_sec, updated_at)
            VALUES (?1, ?2, 0.0, ?3)
            ON CONFLICT(track_id) DO UPDATE SET
                lyrics_json = excluded.lyrics_json,
                updated_at = excluded.updated_at
            "#,
            params![track_id, json, now],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn save_track_lyric_offset(&self, track_id: &str, offset_sec: f64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().to_rfc3339();
        conn.execute(
            r#"
            INSERT INTO track_lyrics_prefs (track_id, lyrics_json, offset_sec, updated_at)
            VALUES (?1, NULL, ?2, ?3)
            ON CONFLICT(track_id) DO UPDATE SET
                offset_sec = excluded.offset_sec,
                updated_at = excluded.updated_at
            "#,
            params![track_id, offset_sec, now],
        )
        .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(())
    }

    pub fn get_track_lyrics_prefs(
        &self,
        track_id: &str,
    ) -> Result<Option<(Option<uphold_core::models::LyricsData>, f64)>> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT lyrics_json, offset_sec FROM track_lyrics_prefs WHERE track_id = ?1",
                params![track_id],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, f64>(1)?)),
            )
            .optional()
            .map_err(|e| UpholdError::Database(e.to_string()))?;
        Ok(row.map(|(json_opt, offset)| {
            let parsed = json_opt.and_then(|j| serde_json::from_str(&j).ok());
            (parsed, offset)
        }))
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

    #[test]
    fn test_local_rescan_does_not_duplicate() {
        let db = Database::in_memory().unwrap();
        let mut t1 = Track::new("local-old-uuid-1", "Song A", "Artist A");
        t1.is_local = true;
        t1.local_path = Some(r"C:\Music\Artist A - Song A.mp3".to_string());
        t1.liked = true;
        t1.play_count = 7;
        t1.source = "local".to_string();
        db.upsert_track(&t1).unwrap();

        let mut t2 = Track::new("local-new-deterministic-id", "Song A", "Artist A");
        t2.is_local = true;
        t2.local_path = Some(r"c:/music/artist a - song a.mp3".to_string());
        t2.source = "local".to_string();
        db.upsert_track(&t2).unwrap();

        let all = db.get_all_tracks().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, "local-old-uuid-1");
        assert!(all[0].liked);
        assert_eq!(all[0].play_count, 7);
    }
}
