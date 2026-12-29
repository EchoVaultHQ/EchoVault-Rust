//! Import only a quiescent, authorized 2.x database into a separate profile.
use rusqlite::{
    Connection, OpenFlags,
    backup::{Backup, StepResult},
    params,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    time::{Duration, Instant},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub const DATABASE: &str = "library-v3.sqlite";
const TABLES: [&str; 7] = [
    "folders",
    "artists",
    "tracks",
    "track_locations",
    "playlists",
    "playlist_tracks",
    "profile",
];
const SCHEMA: &str = r#"
CREATE TABLE folders(id INTEGER PRIMARY KEY,path TEXT UNIQUE,last_scanned_at TEXT) STRICT;
CREATE TABLE artists(id INTEGER PRIMARY KEY,name TEXT UNIQUE,cover TEXT) STRICT;
CREATE TABLE tracks(id INTEGER PRIMARY KEY,folder_id INTEGER REFERENCES folders,artist_id INTEGER REFERENCES artists,
file_path TEXT UNIQUE NOT NULL,title TEXT,album TEXT,artist TEXT,duration REAL,cover TEXT,
isLiked INTEGER DEFAULT 0 CHECK(isLiked IN (0,1)),isEnhanced INTEGER DEFAULT 0 CHECK(isEnhanced IN (0,1)),
noOfPlays INTEGER DEFAULT 0 CHECK(noOfPlays>=0),last_played_at TEXT,file_size INTEGER,content_hash TEXT,
bitDepth INTEGER,sampleRate INTEGER,bitrate INTEGER,loudness_lufs REAL,track_gain_db REAL,track_peak REAL,
album_gain_db REAL,album_peak REAL,loudness_scanned_at TEXT,file_mtime INTEGER) STRICT;
CREATE TABLE track_locations(id INTEGER PRIMARY KEY,track_id INTEGER NOT NULL REFERENCES tracks,folder_id INTEGER REFERENCES folders,
file_path TEXT UNIQUE NOT NULL,file_size INTEGER,added_at TEXT,file_mtime INTEGER) STRICT;
CREATE TABLE playlists(id INTEGER PRIMARY KEY,name TEXT NOT NULL,cover TEXT,created_at TEXT) STRICT;
CREATE TABLE playlist_tracks(playlist_id INTEGER REFERENCES playlists,track_id INTEGER REFERENCES tracks,added_at TEXT,
PRIMARY KEY(playlist_id,track_id)) STRICT;
CREATE TABLE profile(id INTEGER PRIMARY KEY CHECK(id=1),username TEXT,avatar_path TEXT) STRICT;
CREATE TABLE preferences(key TEXT PRIMARY KEY,value TEXT NOT NULL) STRICT;
CREATE TABLE migration(version INTEGER PRIMARY KEY,report TEXT NOT NULL) STRICT;
PRAGMA user_version=1;
"#;

/// Accept only bounded values from the disposable browser export. Never echo unknown keys.
pub fn export_preferences(storage: &Value) -> Value {
    let mut safe = json!({});
    if let Some(map) = storage.as_object() {
        for (k, v) in map {
            let Some(s) = v.as_str() else { continue };
            if match k.as_str() {
                "locale" => matches!(s, "en" | "ja"),
                "ambient" => matches!(s, "0" | "1"),
                "libraryAlbumSort" => matches!(s, "recent" | "az" | "artist"),
                "artistsSort" => matches!(s, "name" | "tracks" | "recent"),
                "accentColor" => {
                    s.len() == 7
                        && s.starts_with('#')
                        && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
                }
                _ => false,
            } {
                safe[k] = v.clone();
            }
        }
    }
    json!({"version":1,"settings":safe})
}

fn validate(db: &Connection) -> Result<()> {
    if db.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))? != "ok"
        || db.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err("integrity failure or orphaned row".into());
    }
    Ok(())
}

fn columns(db: &Connection, schema: &str, table: &str) -> Result<Vec<String>> {
    Ok(db
        .prepare(&format!("PRAGMA {schema}.table_info({table})"))?
        .query_map([], |r| r.get(1))?
        .collect::<rusqlite::Result<_>>()?)
}

fn copy_table(db: &Connection, table: &str) -> Result<Value> {
    let source = columns(db, "legacy", table)?;
    if source.is_empty() {
        if matches!(
            table,
            "profile" | "track_locations" | "artists" | "playlist_tracks" | "playlists"
        ) {
            return Ok(json!({"absent":true}));
        }
        return Err("missing required table".into());
    }
    if !db.query_row("SELECT EXISTS(SELECT 1 FROM legacy.sqlite_schema WHERE type='table' AND name=? AND sql LIKE 'CREATE TABLE%')",[table],|r|r.get::<_,bool>(0))?{return Err("unsupported source object".into())}
    let target = columns(db, "main", table)?;
    let common: Vec<_> = target
        .iter()
        .filter(|c| source.contains(c))
        .map(String::as_str)
        .collect();
    let required: &[&str] = match table {
        "playlist_tracks" => &["playlist_id", "track_id"],
        "tracks" => &["id", "file_path", "isLiked", "noOfPlays"],
        "track_locations" => &["id", "track_id", "file_path"],
        "folders" => &["id", "path"],
        _ => &["id"],
    };
    if !required.iter().all(|c| common.contains(c)) {
        return Err("missing required columns".into());
    }
    let names = common.join(",");
    let order = if table == "playlist_tracks" && common.contains(&"added_at") {
        "added_at DESC,track_id"
    } else {
        "rowid"
    };
    let count = db.execute(
        &format!(
            "INSERT INTO main.{table}({names}) SELECT {names} FROM legacy.{table} ORDER BY {order}"
        ),
        [],
    )?;
    let expected = db.query_row(&format!("SELECT count(*) FROM legacy.{table}"), [], |r| {
        r.get::<_, i64>(0)
    })?;
    if count != usize::try_from(expected)?
        || db
            .prepare(&format!(
                "SELECT {names} FROM legacy.{table} EXCEPT SELECT {names} FROM main.{table}"
            ))?
            .exists([])?
    {
        return Err("row mismatch".into());
    }
    Ok(json!({"rows":count,"columns":common,"unsupported_columns":source.len()-common.len()}))
}

pub fn migrate(source: &Path, profile: &Path, preferences: &Value) -> Result<Value> {
    import(source, profile, preferences, None, |_| Ok(()))
}

fn import(
    source: &Path,
    profile: &Path,
    preferences: &Value,
    space: Option<u64>,
    mut boundary: impl FnMut(&str) -> Result<()>,
) -> Result<Value> {
    let source = source.canonicalize()?;
    if !source.is_file() {
        return Err("expected a 2.x database".into());
    }
    if !profile.try_exists()? {
        let parent = profile
            .parent()
            .ok_or("no profile parent")?
            .canonicalize()?;
        if parent.starts_with(source.parent().unwrap()) {
            return Err("overlapping profiles".into());
        }
        fs::create_dir(profile)?;
    }
    let profile = profile.canonicalize()?;
    if source.starts_with(&profile) || profile.starts_with(source.parent().unwrap()) {
        return Err("profiles must be separate".into());
    }
    for name in ["migration.lock", "migration.pending", DATABASE] {
        if profile.join(name).is_symlink() {
            return Err("profile link rejected".into());
        }
    }
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(profile.join("migration.lock"))?;
    lock.try_lock()?;
    let active = profile.join(DATABASE);
    let journal = profile.join("migration.pending");
    if active.try_exists()? {
        let db = Connection::open_with_flags(active, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        validate(&db)?;
        let report: String =
            db.query_row("SELECT report FROM migration WHERE version=1", [], |r| {
                r.get(0)
            })?;
        if journal.try_exists()? {
            fs::remove_file(journal)?;
        }
        return Ok(serde_json::from_str(&report)?);
    }
    let old = Connection::open_with_flags(&source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    old.execute_batch("PRAGMA trusted_schema=OFF; BEGIN;")?;
    let bytes: i64 = old.query_row(
        "SELECT page_count*page_size FROM pragma_page_count,pragma_page_size",
        [],
        |r| r.get(0),
    )?;
    if space.unwrap_or(fs4::available_space(&profile)?)
        < u64::try_from(bytes)?
            .saturating_mul(3)
            .saturating_add(1048576)
    {
        return Err("insufficient space".into());
    }
    if journal.try_exists()? {
        if fs::read(&journal)? != b"v1 restart from read-only backup" {
            return Err("unknown migration journal".into());
        }
    } else {
        let mut marker = File::create_new(&journal)?;
        marker.write_all(b"v1 restart from read-only backup")?;
        marker.sync_all()?;
        drop(marker);
    }
    boundary("journal")?;
    let stage = tempfile::NamedTempFile::new_in(&profile)?;
    let mut db = Connection::open(stage.path())?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL; ATTACH ':memory:' AS legacy;")?;
    {
        let backup = Backup::new_with_names(&old, "main", &mut db, "legacy")?;
        let start = Instant::now();
        loop {
            match backup.step(256)? {
                StepResult::Done => break,
                StepResult::More if start.elapsed() < Duration::from_secs(120) => continue,
                _ => return Err("backup busy or timeout".into()),
            }
        }
    }
    let mut sha = Sha256::new();
    let mut hash_file = |mut file: File| -> Result<()> {
        let mut buf = [0; 16384];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
        }
        Ok(())
    };
    hash_file(File::open(&source)?)?;
    let mut wal = source.as_os_str().to_owned();
    wal.push("-wal");
    if Path::new(&wal).try_exists()? {
        hash_file(File::open(wal)?)?;
    }
    drop(old);
    boundary("backup")?;
    let tx = db.transaction()?;
    tx.execute_batch(SCHEMA)?;
    let mut report = json!({"version":1,"source_sha256":sha.finalize().iter().map(|b|format!("{b:02x}")).collect::<String>(),"tables":{},
 "excluded":["apple_prefs","credentials","sessions","device ids","pending jobs","unlisted browser settings"],"rollback":"3.x edits stay in 3.x"});
    for table in TABLES {
        report["tables"][table] = copy_table(&tx, table)?;
        boundary(table)?;
    }
    if preferences["version"] != 1 {
        return Err("unsupported preferences version".into());
    }
    let safe = export_preferences(&preferences["settings"]);
    for (k, v) in safe["settings"].as_object().unwrap() {
        tx.execute(
            "INSERT INTO preferences VALUES(?,?)",
            params![k, v.as_str()],
        )?;
    }
    tx.execute("INSERT INTO migration VALUES(1,?)", [report.to_string()])?;
    tx.execute_batch("CREATE INDEX playlist_order ON playlist_tracks(playlist_id,added_at DESC,track_id); CREATE INDEX content ON tracks(content_hash);")?;
    validate(&tx)?;
    tx.commit()?;
    db.execute_batch("DETACH legacy;")?;
    db.close().map_err(|(_, e)| e)?;
    stage.as_file().sync_all()?;
    boundary("validated")?;
    stage.persist_noclobber(active)?;
    boundary("promoted")?;
    fs::remove_file(journal)?;
    Ok(report)
}

pub mod catalog;
mod jobs;
pub mod library;
pub mod playlist;
mod rehearsal;
#[cfg(test)]
mod tests;
pub use rehearsal::rehearse_migration;
