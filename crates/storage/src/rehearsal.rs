use super::*;
// Pinned 2.10.11-beta schema and runtime additions.
const BASE: &str = r#"
CREATE TABLE IF NOT EXISTS folders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  path TEXT UNIQUE,
  last_scanned_at TEXT
);

CREATE TABLE IF NOT EXISTS tracks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  folder_id INTEGER,
  artist_id INTEGER,
  file_path TEXT UNIQUE,
  title TEXT,
  album TEXT,
  artist TEXT,
  duration REAL,
  cover TEXT,
  isLiked INTEGER DEFAULT 0,
  isEnhanced INTEGER DEFAULT 0,
  noOfPlays INTEGER DEFAULT 0,
  last_played_at TEXT,
  file_size INTEGER,
  content_hash TEXT,
  FOREIGN KEY (folder_id) REFERENCES folders(id) ON DELETE CASCADE,
  FOREIGN KEY (artist_id) REFERENCES artists(id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS track_locations (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  track_id INTEGER NOT NULL,
  folder_id INTEGER,
  file_path TEXT UNIQUE,
  file_size INTEGER,
  added_at TEXT DEFAULT (datetime('now')),
  FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE,
  FOREIGN KEY (folder_id) REFERENCES folders(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS artists (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT UNIQUE,
  cover TEXT
);


CREATE TABLE IF NOT EXISTS playlists (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  cover TEXT,
  created_at TEXT DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS playlist_tracks (
  playlist_id INTEGER NOT NULL,
  track_id INTEGER NOT NULL,
  added_at TEXT DEFAULT (datetime('now')),
  PRIMARY KEY (playlist_id, track_id),
  FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
  FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS profile (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  username TEXT DEFAULT '',
  avatar_path TEXT
);


CREATE TABLE IF NOT EXISTS apple_prefs (
  key TEXT PRIMARY KEY,
  value TEXT
);"#;
const EXTRA: &str = r#"ALTER TABLE tracks ADD COLUMN bitDepth INTEGER;
ALTER TABLE tracks ADD COLUMN sampleRate INTEGER;
ALTER TABLE tracks ADD COLUMN bitrate INTEGER;
ALTER TABLE tracks ADD COLUMN loudness_lufs REAL;
ALTER TABLE tracks ADD COLUMN track_gain_db REAL;
ALTER TABLE tracks ADD COLUMN track_peak REAL;
ALTER TABLE tracks ADD COLUMN album_gain_db REAL;
ALTER TABLE tracks ADD COLUMN album_peak REAL;
ALTER TABLE tracks ADD COLUMN loudness_scanned_at TEXT;
ALTER TABLE tracks ADD COLUMN file_mtime INTEGER;
ALTER TABLE track_locations ADD COLUMN file_mtime INTEGER;"#;

use std::path::PathBuf;
pub(super) struct Fixture {
    pub(super) db: Connection,
    pub(super) old: PathBuf,
    pub(super) new: PathBuf,
    pub(super) _dir: tempfile::TempDir,
}
pub(super) fn fixture(current: bool) -> Result<Fixture> {
    #[cfg(not(test))]
    let dir = tempfile::tempdir()?;
    #[cfg(test)]
    let dir = tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))?;
    let new = dir.path().join("v3");
    let old = dir.path().join("v2");
    fs::create_dir(&old)?;
    let old = old.join("library.db");
    let db = Connection::open(&old)?;
    db.execute_batch(BASE)?;
    db.execute_batch("PRAGMA journal_mode=WAL;PRAGMA wal_autocheckpoint=0;
 INSERT INTO folders(id,path) VALUES(2,'missing/音楽');
 INSERT INTO artists(id,name) VALUES(4,'作者');
 INSERT INTO tracks(id,folder_id,artist_id,file_path,title,isLiked,noOfPlays) VALUES(8,2,4,'音楽/A','雨',1,42),(15,2,NULL,'音楽/B',NULL,0,0);
 INSERT INTO track_locations(id,track_id,folder_id,file_path) VALUES(12,8,2,'音楽/C');
 INSERT INTO playlists(id,name) VALUES(5,'夜');
 INSERT INTO playlist_tracks VALUES(5,15,'2020'),(5,8,'2020');
 INSERT INTO profile VALUES(1,'例','avatar.png');
 INSERT INTO apple_prefs VALUES('unknown','excluded-value');")?;
    if current {
        db.execute_batch(EXTRA)?;
        db.execute_batch(
            "UPDATE tracks SET isEnhanced=1,loudness_scanned_at='2022' WHERE id=15;
 UPDATE tracks SET loudness_lufs=0,track_gain_db=2,album_gain_db=1,sampleRate=48000 WHERE id=8;",
        )?;
    } else {
        db.execute_batch("ALTER TABLE tracks DROP COLUMN isEnhanced; ALTER TABLE tracks DROP COLUMN content_hash; ALTER TABLE folders DROP COLUMN last_scanned_at;")?;
    }
    Ok(Fixture {
        db,
        old,
        new,
        _dir: dir,
    })
}
pub(super) fn prefs() -> Value {
    export_preferences(
        &json!({"locale":"ja","ambient":"0","accentColor":"#112233","session":"excluded-value","outputDevice":"untrusted"}),
    )
}

/// Exercise the packaged schema path without accepting paths or opening existing profiles.
pub fn rehearse_migration() -> Result<()> {
    use echovault_domain::{Account, SourceId};
    for current in [false, true] {
        let f = fixture(current)?;
        let wal = f.old.with_file_name("library.db-wal");
        let before = (fs::read(&f.old)?, fs::read(&wal)?);
        let report = migrate(&f.old, &f.new, &prefs())?;
        let dest = f.new.join(DATABASE);
        let db = library::Library::open(&dest)?;
        let ordered = db
            .members(5, &Account::SignedOut)?
            .into_iter()
            .map(|(_, s)| s)
            .collect::<Vec<_>>();
        if ordered
            != [
                SourceId::Local { content: 8 },
                SourceId::Local { content: 15 },
            ]
            || db.paths(8)?.len() != 2
            || db.search("雨", 10, 0)?.first().is_none_or(|s| s.id != 8)
        {
            return Err("migration changed identity or order".into());
        }
        db.set_profile("3.x only", None)?;
        drop(db);
        if report != migrate(&f.old, &f.new, &prefs())?
            || library::Library::open(&dest)?.profile()?.0 != "3.x only"
        {
            return Err("repeat import changed profile".into());
        }
        if before != (fs::read(&f.old)?, fs::read(&wal)?) {
            return Err("source files changed".into());
        }
        drop(f.db);
        let reopened = Connection::open_with_flags(&f.old, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        if !reopened
            .prepare("SELECT 1 FROM profile WHERE username='例'")?
            .exists([])?
        {
            return Err("legacy profile changed".into());
        }
    }
    Ok(())
}
#[test]
fn upgraded_library_and_rollback() -> Result<()> {
    rehearse_migration()
}
