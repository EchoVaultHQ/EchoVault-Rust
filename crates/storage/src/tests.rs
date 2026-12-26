use super::*;
use crate::rehearsal::{fixture, prefs};
use std::path::PathBuf;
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
