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
struct Fixture {
    db: Connection,
    old: PathBuf,
    new: PathBuf,
    _dir: tempfile::TempDir,
}
fn fixture(current: bool) -> Result<Fixture> {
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
fn prefs() -> Value {
    export_preferences(
        &json!({"locale":"ja","ambient":"0","accentColor":"#112233","session":"excluded-value","outputDevice":"untrusted"}),
    )
}
#[test]
fn wal_rollback_and_repeat() -> Result<()> {
    for current in [true, false] {
        let f = fixture(current)?;
        let before = fs::read(&f.old)?;
        let wal = f.old.with_file_name("library.db-wal");
        let pending = fs::read(&wal)?;
        assert!(!pending.is_empty());
        let report = migrate(&f.old, &f.new, &prefs())?;
        assert_eq!(fs::read(&f.old)?, before);
        assert_eq!(fs::read(wal)?, pending);
        assert_eq!(report["tables"]["tracks"]["rows"], 2);
        let db = Connection::open(f.new.join(DATABASE))?;
        let ids:String=db.query_row("SELECT group_concat(track_id,',' ORDER BY added_at DESC,track_id) FROM playlist_tracks",[],|r|r.get(0))?;
        assert_eq!(ids, "8,15");
        assert!(
            db.prepare(
                "SELECT 1 FROM tracks WHERE id=8 AND noOfPlays=42 AND isLiked=1 AND title='雨'"
            )?
            .exists([])?
        );
        if current {
            assert!(db.prepare("SELECT 1 FROM tracks WHERE id=15 AND loudness_scanned_at IS NOT NULL AND loudness_lufs IS NULL AND isEnhanced=1")?.exists([])?);
            assert!(db.prepare("SELECT 1 FROM tracks WHERE id=8 AND loudness_lufs=0 AND track_gain_db=2 AND album_gain_db=1")?.exists([])?);
        }
        db.execute("UPDATE tracks SET noOfPlays=99 WHERE id=8", [])?;
        assert_eq!(migrate(&f.old, &f.new, &prefs())?, report);
        assert!(
            db.prepare("SELECT 1 FROM tracks WHERE noOfPlays=99")?
                .exists([])?
        );
        let original = Connection::open_with_flags(&f.old, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        assert!(
            original
                .prepare("SELECT 1 FROM tracks WHERE noOfPlays=42")?
                .exists([])?
        );
        assert!(!f.new.join("migration.pending").exists());
    }
    Ok(())
}
#[test]
fn restart_at_every_boundary() -> Result<()> {
    for stop in TABLES
        .into_iter()
        .chain(["journal", "backup", "validated", "promoted"])
    {
        let f = fixture(true)?;
        let err = import(&f.old, &f.new, &prefs(), None, |phase| {
            if phase == stop {
                Err("interrupted".into())
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "interrupted");
        assert_eq!(f.new.join(DATABASE).exists(), stop == "promoted");
        assert_eq!(
            migrate(&f.old, &f.new, &prefs())?["tables"]["playlist_tracks"]["rows"],
            2
        );
    }
    Ok(())
}
#[test]
fn fail_closed() -> Result<()> {
    let f = fixture(true)?;
    assert!(import(&f.old, &f.new, &prefs(), Some(0), |_| Ok(())).is_err());
    let nested = f.old.parent().unwrap().join("v3");
    assert!(migrate(&f.old, &nested, &prefs()).is_err());
    assert!(!nested.exists());
    let lock = File::open(f.new.join("migration.lock"))?;
    lock.try_lock()?;
    assert!(migrate(&f.old, &f.new, &prefs()).is_err());
    drop(lock);
    f.db.execute_batch("UPDATE tracks SET noOfPlays='malformed'")?;
    assert!(migrate(&f.old, &f.new, &prefs()).is_err());
    f.db.execute_batch("PRAGMA foreign_keys=OFF; UPDATE tracks SET noOfPlays=1; UPDATE playlist_tracks SET track_id=99 WHERE track_id=15;")?;
    assert!(migrate(&f.old, &f.new, &prefs()).is_err());
    assert!(!f.new.join(DATABASE).exists());
    Ok(())
}
#[test]
fn browser_export_is_revalidated() -> Result<()> {
    let f = fixture(true)?;
    let mut p = prefs();
    assert_eq!(p["settings"].as_object().unwrap().len(), 3);
    p["settings"]["locale"] = json!("untrusted");
    p["settings"]["token"] = json!("excluded-value");
    migrate(&f.old, &f.new, &p)?;
    let db = Connection::open(f.new.join(DATABASE))?;
    assert_eq!(
        db.query_row("SELECT count(*) FROM preferences", [], |r| r
            .get::<_, i64>(0))?,
        2
    );
    assert!(
        !db.prepare("SELECT 1 FROM sqlite_schema WHERE name='apple_prefs'")?
            .exists([])?
    );
    Ok(())
}

#[test]
fn process_exit_before_promotion() -> Result<()> {
    const KEY: &str = "ECHOVAULT_DISPOSABLE_EXIT_TEST";
    if let Some(path) = std::env::var_os(KEY) {
        let dir = PathBuf::from(path).canonicalize()?;
        assert!(
            dir.starts_with(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target")
                    .canonicalize()?
            )
        );
        import(
            &dir.join("v2/library.db"),
            &dir.join("v3"),
            &prefs(),
            None,
            |phase| {
                if phase == "validated" {
                    std::process::exit(73);
                }
                Ok(())
            },
        )?;
        panic!("did not exit");
    }
    let f = fixture(true)?;
    let status = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "tests::process_exit_before_promotion"])
        .env(KEY, f._dir.path())
        .status()?;
    assert_eq!(status.code(), Some(73));
    assert!(!f.new.join(DATABASE).exists());
    assert!(f.new.join("migration.pending").exists());
    migrate(&f.old, &f.new, &prefs())?;
    assert!(f.new.join(DATABASE).exists());
    Ok(())
}
