use super::*;
use echovault_domain::SourceId;
use rusqlite::OptionalExtension;
use std::{
    collections::BTreeSet,
    path::{Component, PathBuf},
};

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub audio: AudioFacts,
}

/// Source metadata only. Renderer and output quality are tracked separately.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioFacts {
    pub extension: String,
    pub size: u64,
    pub depth: u32,
    pub rate: u32,
    pub bitrate: u64,
    pub enhanced: bool,
}

pub struct Library(pub(crate) Connection);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistLocation {
    pub country: Option<String>,
    pub genres: Vec<String>,
    pub manual: bool,
}
pub struct ListeningFacts {
    pub id: i64,
    pub folder: Option<i64>,
    pub plays: i64,
    pub year: Option<u16>,
    pub genres: Vec<String>,
}
fn store_tags(tx: &Connection, id: i64, tags: &serde_json::Value) -> Result<()> {
    let year = &tags["year"];
    let year = year
        .as_i64()
        .or_else(|| year.as_str()?.get(..4)?.parse().ok())
        .filter(|y| (1000..=9999).contains(y));
    let raw = tags.get("genres").or_else(|| tags.get("genre"));
    if year.is_none() && raw.is_none() {
        return Ok(());
    }
    let mut genres = BTreeSet::new();
    if let Some(raw) = raw {
        for value in raw
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(raw))
        {
            if let Some(text) = value.as_str() {
                genres.extend(text.split(';').map(str::trim).filter(|g| !g.is_empty()));
            }
        }
    }
    tx.prepare_cached("INSERT INTO track_tags(track,year,genres) VALUES(?,?,?) ON CONFLICT(track) DO UPDATE SET year=coalesce(excluded.year,year),genres=CASE WHEN ? THEN excluded.genres ELSE genres END")?.execute(params![id,year,serde_json::to_string(&genres)?,raw.is_some()])?;
    Ok(())
}

/// Keep the edition id, play counts, likes and playlist references with
/// the unchanged recording when one of its copies has been replaced.
fn promote_copy(tx: &Connection, track: i64, copy: i64) -> Result<()> {
    if tx.execute("UPDATE tracks SET (folder_id,file_path,file_size,file_mtime)=
        (SELECT folder_id,file_path,file_size,file_mtime FROM track_locations WHERE id=?1 AND track_id=?2)
        WHERE id=?2",params![copy,track])?!=1{return Err("track unavailable".into());}
    tx.execute("DELETE FROM track_locations WHERE id=?", [copy])?;
    Ok(())
}

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 8 {
            return Err("newer schema".into());
        }
        if version < 2 {
            let tx = db.transaction()?;
            if version == 0 {
                tx.execute_batch(SCHEMA)?;
            }
            tx.execute_batch("CREATE INDEX IF NOT EXISTS content ON tracks(content_hash);
 CREATE INDEX IF NOT EXISTS locations ON track_locations(track_id);
 CREATE VIRTUAL TABLE search USING fts5(title,artist,album,content='tracks',content_rowid='id',prefix='2 3');
 INSERT INTO search(search) VALUES('rebuild');
 CREATE TRIGGER index_add AFTER INSERT ON tracks BEGIN
 INSERT INTO search(rowid,title,artist,album) VALUES(new.id,new.title,new.artist,new.album); END;
 CREATE TRIGGER index_drop AFTER DELETE ON tracks BEGIN
 INSERT INTO search(search,rowid,title,artist,album) VALUES('delete',old.id,old.title,old.artist,old.album); END;
 CREATE TRIGGER index_change AFTER UPDATE OF title,artist,album ON tracks BEGIN
 INSERT INTO search(search,rowid,title,artist,album) VALUES('delete',old.id,old.title,old.artist,old.album);
 INSERT INTO search(rowid,title,artist,album) VALUES(new.id,new.title,new.artist,new.album); END;
 CREATE TABLE links(track INTEGER REFERENCES tracks,source TEXT UNIQUE,reason TEXT NOT NULL,preferred INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(track,source)) STRICT;
 CREATE UNIQUE INDEX pinned ON links(track) WHERE preferred=1;
 PRAGMA user_version=2;")?;
            tx.commit()?;
        }
        if version < 3 {
            crate::playlist::upgrade(&mut db)?;
        }
        if version < 4 {
            db.execute_batch("BEGIN; CREATE TABLE jobs(id INTEGER PRIMARY KEY,input TEXT UNIQUE NOT NULL,output TEXT UNIQUE) STRICT; PRAGMA user_version=4; COMMIT;")?;
        }
        if version < 5 {
            db.execute_batch("BEGIN;
 CREATE VIRTUAL TABLE substrings USING fts5(title,artist,album,content='tracks',content_rowid='id',tokenize='trigram');
 INSERT INTO substrings(substrings) VALUES('rebuild');
 CREATE TRIGGER sub_add AFTER INSERT ON tracks BEGIN
 INSERT INTO substrings(rowid,title,artist,album) VALUES(new.id,new.title,new.artist,new.album); END;
 CREATE TRIGGER sub_drop AFTER DELETE ON tracks BEGIN
 INSERT INTO substrings(substrings,rowid,title,artist,album) VALUES('delete',old.id,old.title,old.artist,old.album); END;
 CREATE TRIGGER sub_change AFTER UPDATE OF title,artist,album ON tracks BEGIN
 INSERT INTO substrings(substrings,rowid,title,artist,album) VALUES('delete',old.id,old.title,old.artist,old.album);
 INSERT INTO substrings(rowid,title,artist,album) VALUES(new.id,new.title,new.artist,new.album); END;
 CREATE INDEX title_order ON tracks(lower(title),id);
 PRAGMA user_version=5; COMMIT;")?;
        }
        if version < 6 {
            let tx = db.transaction()?;
            tx.execute_batch("CREATE TABLE track_tags(track INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,year INTEGER,genres TEXT NOT NULL) STRICT; PRAGMA user_version=6;")?;
            tx.commit()?;
        }
        if version < 7 {
            let tx = db.transaction()?;
            tx.execute_batch("CREATE TABLE artist_locations(name TEXT PRIMARY KEY,country TEXT,genres TEXT NOT NULL,manual INTEGER NOT NULL CHECK(manual IN (0,1))) STRICT; PRAGMA user_version=7;")?;
            tx.commit()?;
        }
        if version < 8 {
            crate::catalog::upgrade(&mut db)?;
        }
        Ok(Self(db))
    }

    pub fn search(&self, query: &str, limit: u32, offset: u32) -> Result<Vec<Song>> {
        let terms = query
            .split_whitespace()
            .take(12)
            .map(|s| format!("\"{}\"*", s.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" ");
        let sql = if terms.is_empty() {
            "SELECT id,title,artist,album,duration,file_path,file_size,bitDepth,sampleRate,bitrate,isEnhanced FROM tracks WHERE ?1='' ORDER BY id LIMIT ?2 OFFSET ?3"
        } else {
            "SELECT id,t.title,t.artist,t.album,duration,file_path,file_size,bitDepth,sampleRate,bitrate,isEnhanced FROM (SELECT rowid AS hit FROM search WHERE search MATCH ?1 ORDER BY rowid LIMIT ?2 OFFSET ?3) page JOIN tracks t ON page.hit=t.id ORDER BY t.id"
        };
        let mut stmt = self.0.prepare_cached(sql)?;
        Ok(stmt
            .query_map(params![terms, limit.min(200), offset], |r| {
                Ok(Song {
                    id: r.get(0)?,
                    title: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    artist: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    album: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    duration: r.get::<_, Option<f64>>(4)?.unwrap_or_default(),
                    audio: AudioFacts {
                        extension: Path::new(&r.get::<_, String>(5)?)
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or_default()
                            .to_ascii_lowercase(),
                        size: r.get::<_, Option<i64>>(6)?.unwrap_or_default().max(0) as u64,
                        depth: r
                            .get::<_, Option<i64>>(7)?
                            .unwrap_or_default()
                            .try_into()
                            .unwrap_or_default(),
                        rate: r
                            .get::<_, Option<i64>>(8)?
                            .unwrap_or_default()
                            .try_into()
                            .unwrap_or_default(),
                        bitrate: r.get::<_, Option<i64>>(9)?.unwrap_or_default().max(0) as u64,
                        enhanced: r.get::<_, Option<bool>>(10)?.unwrap_or_default(),
                    },
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn artist_locations(&self) -> Result<std::collections::BTreeMap<String, ArtistLocation>> {
        let mut q = self
            .0
            .prepare("SELECT name,country,genres,manual FROM artist_locations")?;
        let mut rows = q.query([])?;
        let mut out = std::collections::BTreeMap::new();
        while let Some(r) = rows.next()? {
            out.insert(
                r.get(0)?,
                ArtistLocation {
                    country: r.get(1)?,
                    genres: serde_json::from_str(&r.get::<_, String>(2)?)?,
                    manual: r.get(3)?,
                },
            );
        }
        Ok(out)
    }
    pub fn save_artist_location(&self, name: &str, data: &ArtistLocation) -> Result<()> {
        if name.trim().is_empty()
            || data
                .country
                .as_ref()
                .is_some_and(|s| s.len() != 2 || !s.bytes().all(|b| b.is_ascii_uppercase()))
        {
            return Err("invalid artist location".into());
        }
        if !data.manual && self.preference("artistLookup", None)?.as_deref() != Some("1") {
            return Err("artist lookup disabled".into());
        }
        self.0.prepare_cached("INSERT INTO artist_locations VALUES(?,?,?,?) ON CONFLICT(name) DO UPDATE SET country=excluded.country,genres=CASE WHEN excluded.manual THEN artist_locations.genres ELSE excluded.genres END,manual=excluded.manual WHERE excluded.manual OR NOT artist_locations.manual")?.execute(params![name.trim().to_lowercase(),data.country,serde_json::to_string(&data.genres)?,data.manual])?;
        Ok(())
    }
    pub fn listening_facts(&self) -> Result<Vec<ListeningFacts>> {
        let mut stmt=self.0.prepare("SELECT id,folder_id,coalesce(noOfPlays,0),year,genres FROM tracks LEFT JOIN track_tags ON track=id ORDER BY id")?;
        let mut rows = stmt.query([])?;
        let mut facts = Vec::new();
        while let Some(r) = rows.next()? {
            let genres = match r.get::<_, Option<String>>(4)? {
                Some(v) => serde_json::from_str(&v)?,
                None => vec![],
            };
            facts.push(ListeningFacts {
                id: r.get(0)?,
                folder: r.get(1)?,
                plays: r.get(2)?,
                year: r.get(3)?,
                genres,
            });
        }
        Ok(facts)
    }
    pub fn record_play(&self, id: i64) -> Result<()> {
        self.0.execute("UPDATE tracks SET noOfPlays=coalesce(noOfPlays,0)+1,last_played_at=datetime('now') WHERE id=?",[id])?;
        Ok(())
    }

    /// Match the three 2.x Home queries, including the UI limit on recent additions.
    pub fn home_shelves(&self) -> Result<[Vec<i64>; 3]> {
        let ids = |sql: &str| -> Result<Vec<i64>> {
            Ok(self
                .0
                .prepare_cached(sql)?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?)
        };
        Ok([
            ids(
                "SELECT id FROM tracks WHERE last_played_at IS NOT NULL ORDER BY last_played_at DESC,id LIMIT 6",
            )?,
            ids("SELECT id FROM tracks ORDER BY id DESC LIMIT 12")?,
            ids("SELECT id FROM tracks WHERE noOfPlays>0 ORDER BY noOfPlays DESC,id LIMIT 10")?,
        ])
    }

    pub fn covers(&self) -> Result<Vec<(i64, String)>> {
        Ok(self.0.prepare("SELECT id,cover FROM tracks WHERE cover IS NOT NULL AND cover!='' ORDER BY id LIMIT 128")?.query_map([],|r|Ok((r.get(0)?,r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    }
    pub fn paths(&self, id: i64) -> Result<Vec<PathBuf>> {
        Ok(self.0.prepare_cached("SELECT file_path FROM tracks WHERE id=?1 UNION ALL SELECT file_path FROM track_locations WHERE track_id=?1")?.query_map([id],|r|Ok(PathBuf::from(r.get::<_,String>(0)?)))?.collect::<rusqlite::Result<_>>()?)
    }
    /// Only explicitly imported roots are eligible for background discovery.
    pub fn watch_root(&self, root: &Path) -> Result<()> {
        if !root.is_absolute() {
            return Err("absolute scan root required".into());
        }
        let mut roots = self.watched_roots()?;
        if roots.iter().any(|old| root.starts_with(old)) {
            return Ok(());
        }
        roots.retain(|old| !old.starts_with(root));
        roots.push(root.to_owned());
        self.0.execute("INSERT INTO preferences(key,value) VALUES('scan-roots:v1',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(&roots)?])?;
        Ok(())
    }
    pub fn watched_roots(&self) -> Result<Vec<PathBuf>> {
        let data: Option<String> = self
            .0
            .query_row(
                "SELECT value FROM preferences WHERE key='scan-roots:v1'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(data
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default())
    }
    pub fn known_files(&self) -> Result<std::collections::HashMap<PathBuf, (i64, i64)>> {
        let mut q=self.0.prepare("SELECT file_path,file_size,file_mtime FROM tracks WHERE content_hash IS NOT NULL UNION ALL SELECT file_path,file_size,file_mtime FROM track_locations")?;
        Ok(q.query_map([], |r| {
            Ok((
                PathBuf::from(r.get::<_, String>(0)?),
                (
                    r.get::<_, Option<i64>>(1)?.unwrap_or(-1),
                    r.get::<_, Option<i64>>(2)?.unwrap_or(-1),
                ),
            ))
        })?
        .collect::<rusqlite::Result<_>>()?)
    }

    /// A moved recording may be discovered under a second path before the
    /// previous name disappears. Only remove an absent primary with a survivor.
    pub fn promote_survivors(&mut self, root: &Path) -> Result<bool> {
        let copies = {
            let mut query=self.0.prepare("SELECT t.id,t.file_path,l.id,l.file_path FROM tracks t JOIN track_locations l ON l.track_id=t.id ORDER BY t.id,l.id")?;
            query
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        PathBuf::from(r.get::<_, String>(1)?),
                        r.get::<_, i64>(2)?,
                        PathBuf::from(r.get::<_, String>(3)?),
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut changed = false;
        let mut promoted = None;
        for (id, primary, copy, other) in copies {
            if promoted == Some(id)
                || !primary.starts_with(root)
                || !other.starts_with(root)
                || !matches!(primary.try_exists(), Ok(false))
                || !other.is_file()
            {
                continue;
            }
            let tx = self.0.transaction()?;
            promote_copy(&tx, id, copy)?;
            tx.commit()?;
            changed = true;
            promoted = Some(id);
        }
        Ok(changed)
    }

    /// Consume engine batches on the writer. Unseen rows are never discarded.
    pub fn ingest(
        &mut self,
        root: &Path,
        events: &[Value],
        cancelled: impl Fn() -> bool,
    ) -> Result<()> {
        if !root.is_absolute() {
            return Err("absolute scan root required".into());
        }
        for batch in events.chunks(256) {
            let tx = self.0.transaction()?;
            for e in batch {
                if cancelled() {
                    return Err("cancelled".into());
                }
                if e["event"] != "library_file" {
                    continue;
                }
                let path = e["path"].as_str().ok_or("missing path")?;
                let file = Path::new(path);
                if !file.starts_with(root) || file.components().any(|c| c == Component::ParentDir) {
                    return Err("outside root".into());
                }
                if e["unchanged"] == true {
                    continue;
                }
                let dir = file.parent().and_then(Path::to_str).ok_or("invalid path")?;
                let hash = e["hash"].as_str().filter(|h| !h.is_empty());
                let size = e["size"].as_i64();
                let stamp = e["mtime_ms"].as_i64();
                tx.prepare_cached("INSERT OR IGNORE INTO folders(path) VALUES(?)")?
                    .execute([dir])?;
                let folder: i64 = tx
                    .prepare_cached("SELECT id FROM folders WHERE path=?")?
                    .query_row([dir], |r| r.get(0))?;
                let existing:Option<(i64,Option<String>,bool)>=tx.prepare_cached("SELECT id,content_hash,0 FROM tracks WHERE file_path=?1 UNION ALL SELECT t.id,t.content_hash,1 FROM track_locations l JOIN tracks t ON t.id=l.track_id WHERE l.file_path=?1")?.query_row([path],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
                let mut existing = existing;
                if let Some((id, Some(old), alternate)) = &existing
                    && hash.is_some_and(|h| h != old)
                {
                    if *alternate {
                        tx.execute("DELETE FROM track_locations WHERE file_path=?", [path])?;
                        existing = None;
                    } else if let Some(copy) = tx
                        .prepare_cached(
                            "SELECT id FROM track_locations WHERE track_id=? ORDER BY id LIMIT 1",
                        )?
                        .query_row([id], |r| r.get::<_, i64>(0))
                        .optional()?
                    {
                        promote_copy(&tx, *id, copy)?;
                        existing = None;
                    }
                }
                if let Some((id, previous, alternate)) = existing {
                    if alternate {
                        tx.execute(
                            "UPDATE track_locations SET file_size=?,file_mtime=? WHERE file_path=?",
                            params![size, stamp, path],
                        )?;
                    } else if previous.is_some() && hash.is_some() && previous.as_deref() != hash {
                        // Update the existing edition in place. Preserve the listener's
                        // playlists, likes, history and queue occurrence references.
                        let tags = &e["tags"];
                        if !tags.is_object() {
                            continue;
                        }
                        let collision=tx.prepare_cached("SELECT EXISTS(SELECT 1 FROM tracks WHERE content_hash=? AND id!=? AND isEnhanced=0)")?
                            .query_row(params![hash,id],|r|r.get::<_,bool>(0))?;
                        if collision {
                            return Err("content matches another edition; merge required".into());
                        }
                        let title = tags["title"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .or_else(|| file.file_name()?.to_str());
                        tx.execute("UPDATE tracks SET folder_id=?,file_size=?,file_mtime=?,content_hash=?,title=?,album=?,artist=?,duration=?,cover=?,bitDepth=?,sampleRate=?,bitrate=?,loudness_lufs=NULL,track_gain_db=NULL,track_peak=NULL,album_gain_db=NULL,album_peak=NULL,loudness_scanned_at=NULL WHERE id=?",
                            params![folder,size,stamp,hash,title,tags["album"].as_str().unwrap_or_default(),tags["artist"].as_str().filter(|s|!s.is_empty()).unwrap_or("Unknown Artist"),tags["duration"].as_f64().unwrap_or_default(),tags["cover"].as_str(),tags["bit_depth"].as_i64(),tags["sample_rate"].as_i64(),tags["bitrate"].as_i64(),id])?;
                        tx.execute("DELETE FROM track_tags WHERE track=?", [id])?;
                        store_tags(&tx, id, tags)?;
                    } else {
                        store_tags(&tx, id, &e["tags"])?;
                        tx.execute("UPDATE tracks SET file_size=?,file_mtime=?,content_hash=coalesce(content_hash,?) WHERE id=?",params![size,stamp,hash,id])?;
                    }
                    continue;
                }
                let same:Option<i64>=tx.prepare_cached("SELECT id FROM tracks WHERE content_hash=? AND isEnhanced=0 ORDER BY id LIMIT 1")?.query_row([hash],|r|r.get(0)).optional()?;
                if let Some(id) = same {
                    tx.prepare_cached("INSERT INTO track_locations(track_id,folder_id,file_path,file_size,file_mtime) VALUES(?,?,?,?,?)")?.execute(params![id,folder,path,size,stamp])?;
                    continue;
                }
                let tags = &e["tags"];
                let title = tags["title"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| file.file_name()?.to_str());
                tx.prepare_cached("INSERT INTO tracks(folder_id,file_path,content_hash,file_size,file_mtime,title,artist,album,duration,cover,bitDepth,sampleRate,bitrate) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)")?.execute(params![folder,path,hash,size,stamp,title,tags["artist"].as_str(),tags["album"].as_str(),tags["duration"].as_f64(),tags["cover"].as_str(),tags["bit_depth"].as_i64(),tags["sample_rate"].as_i64(),tags["bitrate"].as_i64()])?;
                store_tags(&tx, tx.last_insert_rowid(), tags)?;
            }
            tx.commit()?;
        }
        Ok(())
    }

    pub fn link(&mut self, track: i64, source: &SourceId, reason: &str, pin: bool) -> Result<()> {
        if reason.trim().is_empty() {
            return Err("reason required".into());
        }
        if let SourceId::Local { content } = source
            && i64::try_from(*content)? != track
        {
            return Err("different local edition".into());
        }
        let tx = self.0.transaction()?;
        if pin {
            tx.execute("UPDATE links SET preferred=0 WHERE track=?", [track])?;
        }
        tx.execute("INSERT INTO links VALUES(?,?,?,?) ON CONFLICT(track,source) DO UPDATE SET reason=excluded.reason,preferred=excluded.preferred",params![track,serde_json::to_string(source)?,reason,pin])?;
        tx.commit()?;
        Ok(())
    }
    pub fn unlink(&self, source: &SourceId) -> Result<()> {
        self.0.execute(
            "DELETE FROM links WHERE source=?",
            [serde_json::to_string(source)?],
        )?;
        Ok(())
    }
    pub fn pin(&self, track: i64) -> Result<Option<SourceId>> {
        let value: Option<String> = self
            .0
            .query_row(
                "SELECT source FROM links WHERE track=? AND preferred=1",
                [track],
                |r| r.get(0),
            )
            .optional()?;
        Ok(value.map(|s| serde_json::from_str(&s)).transpose()?)
    }
}

#[derive(Default)]
pub struct WatchBatch(BTreeSet<PathBuf>);
impl WatchBatch {
    pub fn dirty(&mut self, path: PathBuf) {
        if self.0.iter().any(|p| path.starts_with(p)) {
            return;
        }
        self.0.retain(|p| !p.starts_with(&path));
        self.0.insert(path);
    }
    pub fn take(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.0).into_iter().collect()
    }
}

impl Library {
    pub fn preference(&self, key: &str, change: Option<&str>) -> Result<Option<String>> {
        if !matches!(
            key,
            "locale"
                | "theme"
                | "motion"
                | "onboarding-completed:v1"
                | "libraryAlbumSort"
                | "artistsSort"
                | "settingsTab"
                | "artistLookup"
        ) {
            return Err("unsupported setting".into());
        }
        if let Some(value) = change {
            if !matches!(
                (key, value),
                ("locale", "ja" | "en")
                    | ("libraryAlbumSort", "recent" | "az" | "artist")
                    | (
                        "settingsTab",
                        "general"
                            | "playback"
                            | "appearance"
                            | "shortcuts"
                            | "about"
                            | "connectors"
                    )
                    | ("artistsSort", "name" | "tracks" | "recent")
                    | ("theme", "paper" | "obsidian" | "album")
                    | (
                        "motion" | "onboarding-completed:v1" | "artistLookup",
                        "1" | "0"
                    )
            ) {
                return Err("invalid setting".into());
            }
            self.0.execute("INSERT INTO preferences VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,value])?;
        }
        Ok(self
            .0
            .query_row("SELECT value FROM preferences WHERE key=?", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn liked_ids(&self) -> Result<Vec<i64>> {
        Ok(self
            .0
            .prepare("SELECT id FROM tracks WHERE isLiked=1 ORDER BY id")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
}

/// Open a short-lived read snapshot on the search worker. The original global
/// picker uses infix matching and title order, including for short CJK queries.
pub fn matching_tracks(path: &Path, query: &str, limit: i64) -> Result<Vec<i64>> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Ok(vec![]);
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_millis(250))?;
    let (sql, needle) = if q.chars().count() >= 3 && !q.contains(['%', '_']) {
        (
            "SELECT t.id FROM substrings s JOIN tracks t ON s.rowid=t.id WHERE substrings MATCH ?1 ORDER BY lower(t.title),t.id LIMIT ?2",
            format!("\"{}\"", q.replace('"', "\"\"")),
        )
    } else {
        (
            "SELECT id FROM tracks WHERE lower(title) LIKE ?1 OR lower(artist) LIKE ?1 OR lower(album) LIKE ?1 ORDER BY lower(title),id LIMIT ?2",
            format!("%{q}%"),
        )
    };
    let mut stmt = db.prepare(sql)?;
    Ok(stmt
        .query_map(params![needle, limit.clamp(1, 100000)], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

#[test]
fn upgrade_and_preserve_tag_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("generated.db");
    let mut db = Library::open(&path)?;
    let song = serde_json::json!({"event":"library_file","path":dir.path().join("sample.wav"),"tags":{"title":"夜"}});
    db.ingest(dir.path(), std::slice::from_ref(&song), || false)?;
    db.record_play(1)?;
    db.0.execute_batch("DROP TABLE artist_locations;DROP TABLE track_tags;PRAGMA user_version=5;")?;
    drop(db);
    let mut db = Library::open(&path)?;
    assert_eq!(db.listening_facts()?[0].plays, 1);
    let mut changed = song.clone();
    changed["tags"] = serde_json::json!({"year":"2024-01-02","genre":"Jazz;Soul; Jazz"});
    db.ingest(dir.path(), &[changed, song], || false)?;
    let facts = db.listening_facts()?;
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].year, Some(2024));
    assert_eq!(facts[0].genres, ["Jazz", "Soul"]);
    Ok(())
}

#[test]
fn no_background_writes_after_opt_out_or_manual_fix() -> Result<()> {
    let db = Library::open(Path::new(":memory:"))?;
    let mut record = ArtistLocation {
        country: Some("JP".into()),
        genres: vec!["Folk".into()],
        manual: false,
    };
    assert!(db.save_artist_location("A", &record).is_err());
    db.preference("artistLookup", Some("1"))?;
    db.save_artist_location("A", &record)?;
    db.save_artist_location(
        "a",
        &ArtistLocation {
            manual: true,
            country: Some("IN".into()),
            genres: vec![],
        },
    )?;
    db.save_artist_location("A", &record)?;
    let cache = db.artist_locations()?;
    assert_eq!(cache["a"].country.as_deref(), Some("IN"));
    assert_eq!(cache["a"].genres, ["Folk"]);
    db.preference("artistLookup", Some("0"))?;
    record.country = None;
    assert!(db.save_artist_location("B", &record).is_err());
    assert_eq!(db.artist_locations()?.len(), 1);
    Ok(())
}
