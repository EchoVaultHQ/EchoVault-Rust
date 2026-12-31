use echovault_domain::SourceId;
use echovault_storage::{Result, library::*};
use serde_json::json;
use std::path::Path;
#[test]
fn replacements_split_from_unchanged_copies() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut db = Library::open(Path::new(":memory:"))?;
    let file = |name: &str, hash: &str| json!({"event":"library_file","path":root.join(name),"hash":hash,"tags":{"title":hash}});
    db.ingest(
        root,
        &[file("a", "old"), file("b", "old"), file("c", "old")],
        || false,
    )?;
    db.ingest(root, &[file("a", "new")], || false)?;
    assert_eq!(db.paths(1)?, vec![root.join("b"), root.join("c")]);
    assert_eq!(db.paths(2)?, vec![root.join("a")]);
    db.ingest(root, &[file("c", "new")], || false)?;
    assert_eq!(db.paths(1)?, vec![root.join("b")]);
    assert_eq!(db.paths(2)?, vec![root.join("a"), root.join("c")]);
    assert_eq!(db.search("old", 10, 0)?[0].id, 1);
    Ok(())
}
#[test]
fn scans_and_editions() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut db = Library::open(Path::new(":memory:"))?;
    let row = |name: &str, hash: &str, title: &str| json!({"event":"library_file","path":root.join(name),"size":12,"mtime_ms":123,"hash":hash,"tags":{"title":title,"isrc":"same","artist":"作者"}});
    let mut rows = vec![
        row("one/a", "a", "Song"),
        row("two/b", "a", "Song"),
        row("two/c", "b", "Song Explicit"),
        row("three/d", "c", "Song Clean"),
        row("four/e", "d", "Song Remaster"),
    ];
    db.ingest(root, &rows, || false)?;
    rows[0]["unchanged"] = json!(true);
    db.ingest(root, &rows, || false)?;
    db.ingest(root, &[row("renamed", "a", "Song")], || false)?;
    assert_eq!(db.paths(1)?.len(), 3);
    assert_eq!(db.search("Son", 100, 0)?.len(), 4);
    assert_eq!(db.search("作者", 2, 2)?.len(), 2);
    let mut bad = row("broken", "z", "X");
    bad["tags"] = json!(null);
    db.ingest(root, &[bad], || false)?;
    assert_eq!(db.search("broken", 1, 0)?.len(), 1);
    db.ingest(root, &[row("three/d", "different", "Revised")], || false)?;
    let revised = db.search("Revised", 1, 0)?;
    assert_eq!(revised[0].id, 3);
    assert!(db.search("Clean", 1, 0)?.is_empty());
    assert!(
        db.ingest(root, &[row("three/d", "b", "Conflict")], || false)
            .is_err()
    );
    assert_eq!(db.search("Revised", 1, 0)?, revised);
    assert!(db.ingest(root, &rows, || true).is_err());
    assert!(
        db.ingest(root, &[row("../escape", "q", "X")], || false)
            .is_err()
    );
    assert_eq!(db.search("", 100, 0)?.len(), 5);
    let source = SourceId::Catalog {
        storefront: "jp".into(),
        song: "example".into(),
    };
    db.link(1, &source, "user confirmed edition", true)?;
    assert!(db.link(2, &source, "different master", true).is_err());
    assert_eq!(db.pin(1)?, Some(source.clone()));
    db.unlink(&source)?;
    assert_eq!(db.pin(1)?, None);
    let mut watcher = WatchBatch::default();
    for i in 0..500 {
        watcher.dirty(root.join("one").join(i.to_string()));
    }
    watcher.dirty(root.join("one"));
    watcher.dirty(root.join("one-other"));
    assert_eq!(watcher.take().len(), 2);
    Ok(())
}

#[test]
fn desktop_substring_preview() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("v3");
    let mut db = Library::open(&path)?;
    for id in (0..10).rev() {
        db.ingest(temp.path(),&[json!({"event":"library_file","path":temp.path().join(id.to_string()),"tags":{"title":format!("Nocturne {id}"),"artist":"夕暮れの海"}})],||false)?;
    }
    for q in ["ctur", "ct", "暮れの", "海"] {
        let ids = echovault_storage::library::matching_tracks(&path, q, 8)?;
        assert_eq!(ids, vec![10, 9, 8, 7, 6, 5, 4, 3]);
    }
    assert!(echovault_storage::library::matching_tracks(&path, "  ", 8)?.is_empty());
    Ok(())
}

#[test]
fn home_shelves_and_file_facts_survive_reopen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let path = root.join("home.db");
    let mut db = Library::open(&path)?;
    let rows=(1..=16).map(|i|json!({"event":"library_file","path":root.join(format!("{i}.FLAC")),"size":12345,"tags":{"title":"test","bit_depth":24,"sample_rate":96000,"duration":123.4}})).collect::<Vec<_>>();
    db.ingest(root, &rows, || false)?;
    let [jump, added, top] = db.home_shelves()?;
    assert!(jump.is_empty() && top.is_empty());
    assert_eq!(added, (5..=16).rev().collect::<Vec<_>>());
    for id in 1..=14 {
        db.record_play(id)?;
    }
    db.record_play(12)?;
    drop(db);
    let db = Library::open(&path)?;
    let [jump, _, top] = db.home_shelves()?;
    assert_eq!((jump.len(), top.len(), top[0]), (6, 10, 12));
    let audio = &db.search("test", 1, 0)?[0].audio;
    assert_eq!(
        (
            audio.extension.as_str(),
            audio.size,
            audio.depth,
            audio.rate
        ),
        ("flac", 12345, 24, 96000)
    );
    Ok(())
}

#[test]
fn browse_sort_preferences() -> Result<()> {
    let root = tempfile::tempdir()?;
    let file = root.path().join("sort.sqlite");
    let db = Library::open(&file)?;
    db.preference("artistsSort", Some("tracks"))?;
    db.preference("libraryAlbumSort", Some("artist"))?;
    assert!(db.preference("artistsSort", Some("az")).is_err());
    drop(db);
    let db = Library::open(&file)?;
    assert_eq!(
        db.preference("artistsSort", None)?.as_deref(),
        Some("tracks")
    );
    assert_eq!(
        db.preference("libraryAlbumSort", None)?.as_deref(),
        Some("artist")
    );
    Ok(())
}
