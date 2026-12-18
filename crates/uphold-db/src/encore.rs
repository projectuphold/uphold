use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate, TimeZone, Timelike, Utc};
use rusqlite::{params, Connection};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct PlaybackIntervalRecord {
    pub profile_id: String,
    pub instance_id: String,
    pub track_id: String,
    pub track_title: String,
    pub artist_raw: String,
    pub album_id: Option<String>,
    pub album_title: Option<String>,
    pub artwork_url: Option<String>,
    pub source: String,
    pub playlist_id: Option<String>,
    pub playlist_name: Option<String>,
    pub genre: Option<String>,
    pub track_duration_sec: f64,
    pub started_at_utc: DateTime<Utc>,
    pub ended_at_utc: DateTime<Utc>,
    pub listened_sec: f64,
}

#[derive(Debug, Clone)]
pub struct EncoreTrackStat {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub artwork_url: Option<String>,
    pub qualified_plays: u64,
    pub listening_sec: f64,
}

#[derive(Debug, Clone)]
pub struct EncoreArtistStat {
    pub artist: String,
    pub listening_sec: f64,
    pub qualified_plays: u64,
}

#[derive(Debug, Clone)]
pub struct EncoreAlbumStat {
    pub album_key: String,
    pub title: String,
    pub artist: String,
    pub artwork_url: Option<String>,
    pub listening_sec: f64,
}

#[derive(Debug, Clone)]
pub struct EncorePlaylistStat {
    pub playlist_id: String,
    pub name: String,
    pub listening_sec: f64,
}

#[derive(Debug, Clone)]
pub struct EncoreSingleDayTrack {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub artwork_url: Option<String>,
    pub date: NaiveDate,
    pub plays: u64,
}

#[derive(Debug, Clone)]
pub struct EncoreReport {
    pub year: i32,
    pub available_years: Vec<i32>,
    pub is_year_to_date: bool,
    pub recorded_since: Option<NaiveDate>,
    pub history_began_this_year: bool,
    pub total_listening_sec: f64,
    pub total_qualified_plays: u64,
    pub unique_tracks_played: usize,
    pub top_tracks: Vec<EncoreTrackStat>,
    pub top_artists: Vec<EncoreArtistStat>,
    pub top_albums: Vec<EncoreAlbumStat>,
    pub top_playlists: Vec<EncorePlaylistStat>,
    pub active_days: usize,
    pub longest_streak_days: usize,
    pub monthly_seconds: [f64; 12],
    pub top_month: Option<(u32, f64)>,
    pub peak_hour: Option<(u8, f64)>,
    pub unique_artists: usize,
    pub first_time_artists_count: usize,
    pub most_replayed_day: Option<EncoreSingleDayTrack>,
    pub top_artist_share_pct: Option<f32>,
    pub top_genres: Vec<(String, f64)>,
    pub top_album_artwork_url: Option<String>,
}

pub fn qualified_threshold_sec(duration_sec: f64) -> f64 {
    if duration_sec > 1.0 {
        (duration_sec * 0.5).min(30.0)
    } else {
        30.0
    }
}

pub fn split_credited_artists(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown artist") {
        return Vec::new();
    }
    let protected = trimmed
        .replace("Tyler, The Creator", "Tyler\u{001F}The Creator")
        .replace("Earth, Wind & Fire", "Earth\u{001F}Wind\u{001E}Fire")
        .replace("Crosby, Stills, Nash & Young", "Crosby\u{001F}Stills\u{001F}Nash\u{001E}Young");

    let mut normalized = protected.clone();
    for sep in [
        " feat. ", " Feat. ", " FEAT. ",
        " feat ", " Feat ",
        " ft. ", " Ft. ", " FT. ",
        " ft ", " Ft ",
        " featuring ", " Featuring ",
        " & ", " × ", " x ", " / ", "; ",
    ] {
        normalized = normalized.replace(sep, "|");
    }
    normalized = normalized.replace(", ", "|");

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for part in normalized.split('|') {
        let restored = part
            .replace('\u{001F}', ", ")
            .replace('\u{001E}', " & ")
            .trim()
            .to_string();
        if restored.is_empty() || restored.eq_ignore_ascii_case("unknown artist") {
            continue;
        }
        let key = restored.to_lowercase();
        if seen.insert(key) {
            out.push(restored);
        }
    }
    if out.is_empty() {
        out.push(trimmed.to_string());
    }
    out
}

pub fn format_hour_label(hour: u8) -> String {
    match hour % 24 {
        0 => "12 AM".to_string(),
        1..=11 => format!("{hour} AM"),
        12 => "12 PM".to_string(),
        h => format!("{} PM", h - 12),
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TimeSlice {
    pub year: i32,
    pub month: u32,
    pub date: NaiveDate,
    pub hour: u8,
    pub seconds: f64,
}

pub(crate) fn split_interval_by_local_boundaries(
    started_utc: DateTime<Utc>,
    ended_utc: DateTime<Utc>,
    listened_sec: f64,
    offset: FixedOffset,
) -> Vec<TimeSlice> {
    if listened_sec <= 0.0 {
        return Vec::new();
    }
    let start_local = started_utc.with_timezone(&offset);
    let mut end_local = ended_utc.with_timezone(&offset);
    if end_local <= start_local {
        end_local = start_local + Duration::milliseconds((listened_sec * 1000.0).round().max(1.0) as i64);
    }
    let total_span_ms = (end_local - start_local).num_milliseconds().max(1) as f64;

    let mut slices = Vec::new();
    let mut cur = start_local;
    while cur < end_local {
        let next_hour_naive = (cur.date_naive().and_hms_opt(cur.hour(), 0, 0).unwrap()) + Duration::hours(1);
        let next_boundary = offset
            .from_local_datetime(&next_hour_naive)
            .earliest()
            .unwrap_or(end_local);
        let seg_end = if next_boundary > cur && next_boundary < end_local {
            next_boundary
        } else {
            end_local
        };
        let seg_ms = (seg_end - cur).num_milliseconds().max(1) as f64;
        let frac = (seg_ms / total_span_ms).clamp(0.0, 1.0);
        let sec = listened_sec * frac;
        if sec > 0.0 {
            slices.push(TimeSlice {
                year: cur.year(),
                month: cur.month(),
                date: cur.date_naive(),
                hour: cur.hour() as u8,
                seconds: sec,
            });
        }
        cur = seg_end;
    }
    slices
}

pub fn compute_encore_report(
    conn: &Connection,
    profile_id: &str,
    requested_year: Option<i32>,
    offset: FixedOffset,
    now_utc: DateTime<Utc>,
) -> Result<EncoreReport, String> {
    let now_local = now_utc.with_timezone(&offset);
    let current_year = now_local.year();

    let mut raw_intervals: Vec<PlaybackIntervalRecord> = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT profile_id, instance_id, track_id, track_title, artist_raw, album_id, album_title, artwork_url, source, playlist_id, playlist_name, genre, track_duration_sec, started_at_utc, ended_at_utc, listened_sec
                 FROM listening_intervals
                 WHERE profile_id = ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![profile_id], |row| {
                let s_str: String = row.get(13)?;
                let e_str: String = row.get(14)?;
                let s_dt = DateTime::parse_from_rfc3339(&s_str)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or(now_utc);
                let e_dt = DateTime::parse_from_rfc3339(&e_str)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or(s_dt);
                Ok(PlaybackIntervalRecord {
                    profile_id: row.get(0)?,
                    instance_id: row.get(1)?,
                    track_id: row.get(2)?,
                    track_title: row.get(3)?,
                    artist_raw: row.get(4)?,
                    album_id: row.get(5)?,
                    album_title: row.get(6)?,
                    artwork_url: row.get(7)?,
                    source: row.get(8)?,
                    playlist_id: row.get(9)?,
                    playlist_name: row.get(10)?,
                    genre: row.get(11)?,
                    track_duration_sec: row.get(12)?,
                    started_at_utc: s_dt,
                    ended_at_utc: e_dt,
                    listened_sec: row.get(15)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            raw_intervals.push(r.map_err(|e| e.to_string())?);
        }
    }

    struct QualifiedRow {
        track_id: String,
        track_title: String,
        artist_raw: String,
        artwork_url: Option<String>,
        qualified_at_utc: DateTime<Utc>,
    }
    let mut raw_plays: Vec<QualifiedRow> = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT track_id, track_title, artist_raw, artwork_url, qualified_at_utc
                 FROM qualified_plays
                 WHERE profile_id = ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![profile_id], |row| {
                let q_str: String = row.get(4)?;
                let q_dt = DateTime::parse_from_rfc3339(&q_str)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or(now_utc);
                Ok(QualifiedRow {
                    track_id: row.get(0)?,
                    track_title: row.get(1)?,
                    artist_raw: row.get(2)?,
                    artwork_url: row.get(3)?,
                    qualified_at_utc: q_dt,
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            raw_plays.push(r.map_err(|e| e.to_string())?);
        }
    }

    // Recover all historical plays & track durations from legacy listening_history + tracks
    let mut track_play_counts_seen: HashMap<String, u64> = HashMap::new();
    for qp in &raw_plays {
        *track_play_counts_seen.entry(qp.track_id.clone()).or_insert(0) += 1;
    }

    if let Ok(mut stmt) = conn.prepare(
        "SELECT h.track_id, h.played_at,
                COALESCE(t.title, ''), COALESCE(t.artist, ''), t.album,
                COALESCE(t.duration, 0.0), t.artwork_url, COALESCE(t.source, 'local')
         FROM listening_history h
         LEFT JOIN tracks t ON t.id = h.track_id",
    ) {
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, f64>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
            ))
        }) {
            let existing_qps: Vec<(String, i64)> = raw_plays
                .iter()
                .map(|q| (q.track_id.clone(), q.qualified_at_utc.timestamp()))
                .collect();
            let existing_ivs: Vec<(String, i64)> = raw_intervals
                .iter()
                .map(|iv| (iv.track_id.clone(), iv.ended_at_utc.timestamp()))
                .collect();

            for (idx, row) in rows.flatten().enumerate() {
                let (tid, played_at_str, title, artist, album, dur, art_url, source) = row;
                let Ok(dt) = DateTime::parse_from_rfc3339(&played_at_str) else {
                    continue;
                };
                let played_utc = dt.with_timezone(&Utc);
                let ts = played_utc.timestamp();
                let already_qp = existing_qps
                    .iter()
                    .any(|(q_tid, q_ts)| q_tid == &tid && (q_ts - ts).abs() <= 2);
                if !already_qp {
                    raw_plays.push(QualifiedRow {
                        track_id: tid.clone(),
                        track_title: if title.is_empty() { tid.clone() } else { title.clone() },
                        artist_raw: artist.clone(),
                        artwork_url: art_url.clone(),
                        qualified_at_utc: played_utc,
                    });
                    *track_play_counts_seen.entry(tid.clone()).or_insert(0) += 1;
                }
                let has_iv = existing_ivs
                    .iter()
                    .any(|(i_tid, i_ts)| i_tid == &tid && (i_ts - ts).abs() <= 300);
                if !has_iv {
                    let est_sec = if dur > 1.0 { dur } else { 30.0 };
                    raw_intervals.push(PlaybackIntervalRecord {
                        profile_id: profile_id.to_string(),
                        instance_id: format!("legacy-h-{idx}-{ts}"),
                        track_id: tid,
                        track_title: title,
                        artist_raw: artist,
                        album_id: None,
                        album_title: album,
                        artwork_url: art_url,
                        source,
                        playlist_id: None,
                        playlist_name: None,
                        genre: None,
                        track_duration_sec: dur,
                        started_at_utc: played_utc - Duration::seconds(est_sec.round() as i64),
                        ended_at_utc: played_utc,
                        listened_sec: est_sec,
                    });
                }
            }
        }
    }

    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, title, artist, album, duration, artwork_url, source, play_count
         FROM tracks
         WHERE play_count > 0",
    ) {
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)?,
            ))
        }) {
            for (tid, title, artist, album, dur, art_url, source, pc) in rows.flatten() {
                let target_pc = pc.max(0) as u64;
                let seen = track_play_counts_seen.get(&tid).copied().unwrap_or(0);
                if target_pc > seen {
                    let extra = target_pc - seen;
                    let est_sec = if dur > 1.0 { dur } else { 30.0 };
                    for k in 0..extra {
                        raw_plays.push(QualifiedRow {
                            track_id: tid.clone(),
                            track_title: title.clone(),
                            artist_raw: artist.clone(),
                            artwork_url: art_url.clone(),
                            qualified_at_utc: now_utc,
                        });
                        raw_intervals.push(PlaybackIntervalRecord {
                            profile_id: profile_id.to_string(),
                            instance_id: format!("legacy-pc-{tid}-{k}"),
                            track_id: tid.clone(),
                            track_title: title.clone(),
                            artist_raw: artist.clone(),
                            album_id: None,
                            album_title: album.clone(),
                            artwork_url: art_url.clone(),
                            source: source.clone(),
                            playlist_id: None,
                            playlist_name: None,
                            genre: None,
                            track_duration_sec: dur,
                            started_at_utc: now_utc - Duration::seconds(est_sec.round() as i64),
                            ended_at_utc: now_utc,
                            listened_sec: est_sec,
                        });
                    }
                }
            }
        }
    }

    let mut years_set: BTreeSet<i32> = BTreeSet::new();
    let mut first_ever_date: Option<NaiveDate> = None;
    let mut first_artist_year: HashMap<String, i32> = HashMap::new();

    for iv in &raw_intervals {
        let slices = split_interval_by_local_boundaries(iv.started_at_utc, iv.ended_at_utc, iv.listened_sec, offset);
        let artists = split_credited_artists(&iv.artist_raw);
        for sl in slices {
            if sl.seconds <= 0.0 {
                continue;
            }
            years_set.insert(sl.year);
            first_ever_date = Some(first_ever_date.map_or(sl.date, |d| d.min(sl.date)));
            for a in &artists {
                let k = a.to_lowercase();
                first_artist_year
                    .entry(k)
                    .and_modify(|y| *y = (*y).min(sl.year))
                    .or_insert(sl.year);
            }
        }
    }
    for qp in &raw_plays {
        let ld = qp.qualified_at_utc.with_timezone(&offset);
        let y = ld.year();
        let d = ld.date_naive();
        years_set.insert(y);
        first_ever_date = Some(first_ever_date.map_or(d, |prev| prev.min(d)));
        for a in split_credited_artists(&qp.artist_raw) {
            let k = a.to_lowercase();
            first_artist_year
                .entry(k)
                .and_modify(|prev| *prev = (*prev).min(y))
                .or_insert(y);
        }
    }

    let available_years: Vec<i32> = years_set.into_iter().rev().collect();
    let target_year = requested_year
        .filter(|y| available_years.contains(y))
        .or_else(|| available_years.first().copied())
        .unwrap_or(current_year);

    let mut total_listening_sec = 0.0_f64;
    let mut monthly_seconds = [0.0_f64; 12];
    let mut hour_seconds = [0.0_f64; 24];
    let mut active_days_set: BTreeSet<NaiveDate> = BTreeSet::new();
    let mut earliest_in_year: Option<NaiveDate> = None;

    struct TrackAcc {
        title: String,
        artist: String,
        artwork_url: Option<String>,
        plays: u64,
        sec: f64,
    }
    let mut tracks_acc: HashMap<String, TrackAcc> = HashMap::new();

    struct ArtistAcc {
        display: String,
        sec: f64,
        plays: u64,
    }
    let mut artists_acc: HashMap<String, ArtistAcc> = HashMap::new();
    let mut total_attributable_artist_sec = 0.0_f64;

    struct AlbumAcc {
        title: String,
        artist: String,
        artwork_url: Option<String>,
        sec: f64,
    }
    let mut albums_acc: HashMap<String, AlbumAcc> = HashMap::new();

    struct PlaylistAcc {
        name: String,
        sec: f64,
    }
    let mut playlists_acc: HashMap<String, PlaylistAcc> = HashMap::new();
    let mut genres_acc: HashMap<String, (String, f64)> = HashMap::new();

    for iv in &raw_intervals {
        let slices = split_interval_by_local_boundaries(iv.started_at_utc, iv.ended_at_utc, iv.listened_sec, offset);
        let artists = split_credited_artists(&iv.artist_raw);
        let mut year_sec = 0.0_f64;
        for sl in slices {
            if sl.year != target_year || sl.seconds <= 0.0 {
                continue;
            }
            year_sec += sl.seconds;
            total_listening_sec += sl.seconds;
            if (1..=12).contains(&sl.month) {
                monthly_seconds[(sl.month - 1) as usize] += sl.seconds;
            }
            hour_seconds[(sl.hour as usize).min(23)] += sl.seconds;
            active_days_set.insert(sl.date);
            earliest_in_year = Some(earliest_in_year.map_or(sl.date, |d| d.min(sl.date)));
        }
        if year_sec <= 0.0 {
            continue;
        }

        let t_entry = tracks_acc.entry(iv.track_id.clone()).or_insert_with(|| TrackAcc {
            title: iv.track_title.clone(),
            artist: iv.artist_raw.clone(),
            artwork_url: iv.artwork_url.clone(),
            plays: 0,
            sec: 0.0,
        });
        t_entry.sec += year_sec;
        if t_entry.artwork_url.is_none() {
            t_entry.artwork_url = iv.artwork_url.clone();
        }

        if !artists.is_empty() {
            let split_sec = year_sec / artists.len() as f64;
            total_attributable_artist_sec += year_sec;
            for a in artists {
                let key = a.to_lowercase();
                let ae = artists_acc.entry(key).or_insert_with(|| ArtistAcc {
                    display: a,
                    sec: 0.0,
                    plays: 0,
                });
                ae.sec += split_sec;
            }
        }

        if let Some(ref alb_title_raw) = iv.album_title {
            let alb_title = alb_title_raw.trim();
            if !alb_title.is_empty() && !alb_title.eq_ignore_ascii_case("unknown album") {
                let alb_key = iv
                    .album_id
                    .as_deref()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(|s| format!("id:{s}"))
                    .unwrap_or_else(|| format!("ta:{}|{}", alb_title.to_lowercase(), iv.artist_raw.trim().to_lowercase()));
                let alb_e = albums_acc.entry(alb_key).or_insert_with(|| AlbumAcc {
                    title: alb_title.to_string(),
                    artist: iv.artist_raw.clone(),
                    artwork_url: iv.artwork_url.clone(),
                    sec: 0.0,
                });
                alb_e.sec += year_sec;
                if alb_e.artwork_url.is_none() {
                    alb_e.artwork_url = iv.artwork_url.clone();
                }
            }
        }

        if let Some(ref pl_id) = iv.playlist_id {
            let pid = pl_id.trim();
            if !pid.is_empty() {
                let pname = iv
                    .playlist_name
                    .as_deref()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Playlist")
                    .to_string();
                let pe = playlists_acc.entry(pid.to_string()).or_insert_with(|| PlaylistAcc {
                    name: pname,
                    sec: 0.0,
                });
                pe.sec += year_sec;
            }
        }

        if let Some(ref g_raw) = iv.genre {
            let g = g_raw.trim();
            if !g.is_empty() && !g.eq_ignore_ascii_case("unknown") {
                let ge = genres_acc.entry(g.to_lowercase()).or_insert_with(|| (g.to_string(), 0.0));
                ge.1 += year_sec;
            }
        }
    }

    let mut total_qualified_plays = 0u64;
    let mut day_track_plays: HashMap<(NaiveDate, String), (u64, String, String, Option<String>)> = HashMap::new();

    for qp in &raw_plays {
        let ld = qp.qualified_at_utc.with_timezone(&offset);
        if ld.year() != target_year {
            continue;
        }
        let d = ld.date_naive();
        total_qualified_plays += 1;
        active_days_set.insert(d);
        earliest_in_year = Some(earliest_in_year.map_or(d, |prev| prev.min(d)));

        let t_entry = tracks_acc.entry(qp.track_id.clone()).or_insert_with(|| TrackAcc {
            title: qp.track_title.clone(),
            artist: qp.artist_raw.clone(),
            artwork_url: qp.artwork_url.clone(),
            plays: 0,
            sec: 0.0,
        });
        t_entry.plays += 1;
        if t_entry.artwork_url.is_none() {
            t_entry.artwork_url = qp.artwork_url.clone();
        }

        for a in split_credited_artists(&qp.artist_raw) {
            let key = a.to_lowercase();
            let ae = artists_acc.entry(key).or_insert_with(|| ArtistAcc {
                display: a,
                sec: 0.0,
                plays: 0,
            });
            ae.plays += 1;
        }

        let dt_entry = day_track_plays
            .entry((d, qp.track_id.clone()))
            .or_insert_with(|| (0, qp.track_title.clone(), qp.artist_raw.clone(), qp.artwork_url.clone()));
        dt_entry.0 += 1;
    }

    let unique_tracks_played = tracks_acc
        .values()
        .filter(|t| t.plays > 0 || t.sec > 0.0)
        .count();

    let mut top_tracks: Vec<EncoreTrackStat> = tracks_acc
        .into_iter()
        .filter(|(_, t)| t.plays > 0 || t.sec > 0.0)
        .map(|(id, t)| EncoreTrackStat {
            track_id: id,
            title: t.title,
            artist: t.artist,
            artwork_url: t.artwork_url,
            qualified_plays: t.plays,
            listening_sec: t.sec,
        })
        .collect();
    top_tracks.sort_by(|a, b| {
        b.qualified_plays
            .cmp(&a.qualified_plays)
            .then_with(|| b.listening_sec.total_cmp(&a.listening_sec))
            .then_with(|| a.title.cmp(&b.title))
    });
    top_tracks.truncate(5);

    let unique_artists = artists_acc.len();
    let first_time_artists_count = artists_acc
        .keys()
        .filter(|k| first_artist_year.get(*k).copied() == Some(target_year))
        .count();

    let mut top_artists: Vec<EncoreArtistStat> = artists_acc
        .into_values()
        .map(|a| EncoreArtistStat {
            artist: a.display,
            listening_sec: a.sec,
            qualified_plays: a.plays,
        })
        .collect();
    top_artists.sort_by(|a, b| {
        b.listening_sec
            .total_cmp(&a.listening_sec)
            .then_with(|| b.qualified_plays.cmp(&a.qualified_plays))
            .then_with(|| a.artist.cmp(&b.artist))
    });
    let top_artist_share_pct = if total_attributable_artist_sec > 0.0 {
        top_artists
            .first()
            .map(|a| ((a.listening_sec / total_attributable_artist_sec) * 100.0) as f32)
    } else {
        None
    };
    top_artists.truncate(5);

    let mut top_albums: Vec<EncoreAlbumStat> = albums_acc
        .into_iter()
        .map(|(k, a)| EncoreAlbumStat {
            album_key: k,
            title: a.title,
            artist: a.artist,
            artwork_url: a.artwork_url,
            listening_sec: a.sec,
        })
        .collect();
    top_albums.sort_by(|a, b| b.listening_sec.total_cmp(&a.listening_sec).then_with(|| a.title.cmp(&b.title)));
    let top_album_artwork_url = top_albums
        .first()
        .and_then(|a| a.artwork_url.clone())
        .or_else(|| top_tracks.first().and_then(|t| t.artwork_url.clone()));
    top_albums.truncate(5);

    let mut top_playlists: Vec<EncorePlaylistStat> = playlists_acc
        .into_iter()
        .map(|(id, p)| EncorePlaylistStat {
            playlist_id: id,
            name: p.name,
            listening_sec: p.sec,
        })
        .collect();
    top_playlists.sort_by(|a, b| b.listening_sec.total_cmp(&a.listening_sec).then_with(|| a.name.cmp(&b.name)));
    top_playlists.truncate(5);

    let mut top_genres: Vec<(String, f64)> = genres_acc.into_values().collect();
    top_genres.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_genres.truncate(5);

    let active_days = active_days_set.len();
    let mut longest_streak_days = 0usize;
    let mut cur_streak = 0usize;
    let mut prev_day: Option<NaiveDate> = None;
    for d in &active_days_set {
        if prev_day.map_or(false, |p| *d == p + Duration::days(1)) {
            cur_streak += 1;
        } else {
            cur_streak = 1;
        }
        longest_streak_days = longest_streak_days.max(cur_streak);
        prev_day = Some(*d);
    }

    let top_month = monthly_seconds
        .iter()
        .enumerate()
        .filter(|(_, &s)| s > 0.0)
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(idx, &s)| ((idx + 1) as u32, s));

    let peak_hour = hour_seconds
        .iter()
        .enumerate()
        .filter(|(_, &s)| s > 0.0)
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(h, &s)| (h as u8, s));

    let most_replayed_day = day_track_plays
        .into_iter()
        .filter(|(_, (plays, _, _, _))| *plays >= 2)
        .max_by(|a, b| a.1 .0.cmp(&b.1 .0).then_with(|| a.0 .0.cmp(&b.0 .0)))
        .map(|((date, track_id), (plays, title, artist, artwork_url))| EncoreSingleDayTrack {
            track_id,
            title,
            artist,
            artwork_url,
            date,
            plays,
        });

    let jan1 = NaiveDate::from_ymd_opt(target_year, 1, 1).unwrap();
    let recorded_since = earliest_in_year.filter(|d| *d > jan1);
    let history_began_this_year = first_ever_date.map_or(false, |d| d.year() == target_year);

    Ok(EncoreReport {
        year: target_year,
        available_years,
        is_year_to_date: target_year == current_year,
        recorded_since,
        history_began_this_year,
        total_listening_sec,
        total_qualified_plays,
        unique_tracks_played,
        top_tracks,
        top_artists,
        top_albums,
        top_playlists,
        active_days,
        longest_streak_days,
        monthly_seconds,
        top_month,
        peak_hour,
        unique_artists,
        first_time_artists_count,
        most_replayed_day,
        top_artist_share_pct,
        top_genres,
        top_album_artwork_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_mem_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE listening_intervals (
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
            CREATE TABLE qualified_plays (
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
            "#,
        )
        .unwrap();
        conn
    }

    fn insert_iv(conn: &Connection, rec: &PlaybackIntervalRecord) {
        conn.execute(
            "INSERT INTO listening_intervals (profile_id, instance_id, track_id, track_title, artist_raw, album_id, album_title, artwork_url, source, playlist_id, playlist_name, genre, track_duration_sec, started_at_utc, ended_at_utc, listened_sec)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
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
        .unwrap();
    }

    fn insert_qp(conn: &Connection, rec: &PlaybackIntervalRecord, q_at: DateTime<Utc>) {
        conn.execute(
            "INSERT OR IGNORE INTO qualified_plays (profile_id, instance_id, track_id, track_title, artist_raw, album_id, album_title, artwork_url, source, playlist_id, playlist_name, genre, qualified_at_utc)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
                q_at.to_rfc3339(),
            ],
        )
        .unwrap();
    }

    #[test]
    fn test_encore_no_data() {
        let conn = setup_mem_db();
        let offset = FixedOffset::east_opt(0).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 6, 15, 12, 0, 0).unwrap();
        let rep = compute_encore_report(&conn, "local", None, offset, now).unwrap();
        assert_eq!(rep.total_listening_sec, 0.0);
        assert_eq!(rep.total_qualified_plays, 0);
        assert!(rep.available_years.is_empty());
        assert!(rep.top_tracks.is_empty());
    }

    #[test]
    fn test_qualified_threshold_30s_or_half() {
        assert!((qualified_threshold_sec(200.0) - 30.0).abs() < 1e-6);
        assert!((qualified_threshold_sec(40.0) - 20.0).abs() < 1e-6);
        assert!((qualified_threshold_sec(0.0) - 30.0).abs() < 1e-6);
    }

    #[test]
    fn test_midnight_and_year_boundary_split() {
        let conn = setup_mem_db();
        let offset = FixedOffset::west_opt(5 * 3600).unwrap();
        // Local 2025-12-31 23:59:30 -> 2026-01-01 00:01:00 (90s total: 30s in 2025, 60s in 2026)
        let s_local = offset.with_ymd_and_hms(2025, 12, 31, 23, 59, 30).unwrap();
        let e_local = offset.with_ymd_and_hms(2026, 1, 1, 0, 1, 0).unwrap();
        let rec = PlaybackIntervalRecord {
            profile_id: "local".into(),
            instance_id: "inst-1".into(),
            track_id: "tr-1".into(),
            track_title: "Midnight Groove".into(),
            artist_raw: "Tyler, The Creator & Kali Uchis".into(),
            album_id: Some("alb-1".into()),
            album_title: Some("Igor".into()),
            artwork_url: None,
            source: "youtube".into(),
            playlist_id: Some("pl-late".into()),
            playlist_name: Some("Late Night".into()),
            genre: Some("Hip-Hop".into()),
            track_duration_sec: 180.0,
            started_at_utc: s_local.with_timezone(&Utc),
            ended_at_utc: e_local.with_timezone(&Utc),
            listened_sec: 90.0,
        };
        insert_iv(&conn, &rec);
        insert_qp(&conn, &rec, e_local.with_timezone(&Utc));
        // Duplicate instance_id must not double-count qualified play
        insert_qp(&conn, &rec, e_local.with_timezone(&Utc));

        let now = Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap();
        let r2025 = compute_encore_report(&conn, "local", Some(2025), offset, now).unwrap();
        let r2026 = compute_encore_report(&conn, "local", Some(2026), offset, now).unwrap();

        assert!((r2025.total_listening_sec - 30.0).abs() < 0.01);
        assert_eq!(r2025.total_qualified_plays, 0);
        assert!((r2026.total_listening_sec - 60.0).abs() < 0.01);
        assert_eq!(r2026.total_qualified_plays, 1);
        // Credited artists split equally (30s each) and Tyler, The Creator stays intact!
        assert_eq!(r2026.top_artists.len(), 2);
        assert!((r2026.top_artists[0].listening_sec - 30.0).abs() < 0.01);
        assert!((r2026.top_artist_share_pct.unwrap() - 50.0).abs() < 0.1);
        assert!(r2026.top_artists.iter().any(|a| a.artist == "Tyler, The Creator"));
        assert!(!r2026.history_began_this_year);
        assert!(r2025.history_began_this_year);
    }

    #[test]
    fn test_single_day_repeat_and_streak_and_playlist() {
        let conn = setup_mem_db();
        let offset = FixedOffset::east_opt(0).unwrap();
        for (i, day) in [10u32, 11, 12, 14].iter().enumerate() {
            let s = offset.with_ymd_and_hms(2026, 2, *day, 20, 0, 0).unwrap();
            let e = s + Duration::seconds(45);
            let rec = PlaybackIntervalRecord {
                profile_id: "local".into(),
                instance_id: format!("d-{i}"),
                track_id: "tr-a".into(),
                track_title: "長い曲名 Remix (Live)".into(),
                artist_raw: "Artist A".into(),
                album_id: None,
                album_title: None,
                artwork_url: None,
                source: "local".into(),
                playlist_id: if i == 0 { Some("pl-1".into()) } else { None },
                playlist_name: if i == 0 { Some("My Queue".into()) } else { None },
                genre: None,
                track_duration_sec: 120.0,
                started_at_utc: s.with_timezone(&Utc),
                ended_at_utc: e.with_timezone(&Utc),
                listened_sec: 45.0,
            };
            insert_iv(&conn, &rec);
            insert_qp(&conn, &rec, e.with_timezone(&Utc));
        }
        // 2 extra plays on day 12 -> 3 plays on 2026-02-12
        for extra in 0..2 {
            let s = offset.with_ymd_and_hms(2026, 2, 12, 21, extra * 5, 0).unwrap();
            let e = s + Duration::seconds(35);
            let rec = PlaybackIntervalRecord {
                profile_id: "local".into(),
                instance_id: format!("d12-{extra}"),
                track_id: "tr-a".into(),
                track_title: "長い曲名 Remix (Live)".into(),
                artist_raw: "Artist A".into(),
                album_id: None,
                album_title: None,
                artwork_url: None,
                source: "local".into(),
                playlist_id: None,
                playlist_name: None,
                genre: None,
                track_duration_sec: 120.0,
                started_at_utc: s.with_timezone(&Utc),
                ended_at_utc: e.with_timezone(&Utc),
                listened_sec: 35.0,
            };
            insert_iv(&conn, &rec);
            insert_qp(&conn, &rec, e.with_timezone(&Utc));
        }

        let now = Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap();
        let rep = compute_encore_report(&conn, "local", Some(2026), offset, now).unwrap();
        assert_eq!(rep.active_days, 4);
        assert_eq!(rep.longest_streak_days, 3);
        assert_eq!(rep.top_playlists.len(), 1);
        assert!((rep.top_playlists[0].listening_sec - 45.0).abs() < 0.01);
        assert!(rep.top_albums.is_empty());
        let mrd = rep.most_replayed_day.unwrap();
        assert_eq!(mrd.plays, 3);
        assert_eq!(mrd.date, NaiveDate::from_ymd_opt(2026, 2, 12).unwrap());
    }

    #[test]
    fn test_legacy_listening_history_and_play_count_backfill() {
        let conn = setup_mem_db();
        conn.execute_batch(
            r#"
            CREATE TABLE tracks (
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
                source TEXT NOT NULL DEFAULT 'local'
            );
            CREATE TABLE listening_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_id TEXT NOT NULL,
                played_at TEXT NOT NULL
            );
            "#,
        )
        .unwrap();

        conn.execute(
            "INSERT INTO tracks (id, title, artist, album, duration, play_count, source) VALUES ('tr-legacy', 'Old Fav', 'Artist Old', 'Old Album', 180.0, 3, 'local')",
            [],
        )
        .unwrap();
        let old_ts = FixedOffset::east_opt(0).unwrap().with_ymd_and_hms(2026, 1, 15, 18, 0, 0).unwrap();
        conn.execute(
            "INSERT INTO listening_history (track_id, played_at) VALUES ('tr-legacy', ?1)",
            params![old_ts.with_timezone(&Utc).to_rfc3339()],
        )
        .unwrap();

        let now = Utc.with_ymd_and_hms(2026, 12, 17, 12, 0, 0).unwrap();
        let rep = compute_encore_report(&conn, "local", Some(2026), FixedOffset::east_opt(0).unwrap(), now).unwrap();
        assert_eq!(rep.total_qualified_plays, 3);
        assert!((rep.total_listening_sec - 540.0).abs() < 0.01);
        assert_eq!(rep.top_tracks[0].title, "Old Fav");
        assert_eq!(rep.top_tracks[0].qualified_plays, 3);
        assert_eq!(rep.top_albums[0].title, "Old Album");
    }
}
