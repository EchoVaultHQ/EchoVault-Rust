//! Coalesce file arrivals outside GPUI. Missing or unavailable roots never imply deletion.
use super::*;
use std::{collections::HashMap, time::UNIX_EPOCH};

fn stamp(path: &Path) -> Option<(i64, i64)> {
    let m = path.symlink_metadata().ok()?;
    if !m.is_file() {
        return None;
    }
    Some((
        i64::try_from(m.len()).ok()?,
        i64::try_from(
            m.modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_millis(),
        )
        .ok()?,
    ))
}
fn pending(root: &Path, known: &HashMap<PathBuf, (i64, i64)>) -> Vec<(PathBuf, (i64, i64))> {
    let mut pending = vec![];
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let Ok(children) = fs::read_dir(dir) else {
            continue;
        };
        for child in children.flatten() {
            let Ok(kind) = child.file_type() else {
                continue;
            };
            let path = child.path();
            if kind.is_dir() {
                if path
                    .canonicalize()
                    .is_ok_and(|p| p == path && p.starts_with(root))
                {
                    dirs.push(path);
                }
                continue;
            }
            if !kind.is_file()
                || !path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| {
                        IMPORT_EXTENSIONS
                            .iter()
                            .any(|s| ext.eq_ignore_ascii_case(&s[1..]))
                    })
            {
                continue;
            }
            if let Some(current) = stamp(&path)
                && known.get(&path) != Some(&current)
            {
                pending.push((path, current));
            }
        }
    }
    pending
}
pub(super) fn refresh(binary: &Path, dir: &Path, db: &mut Library) -> Result<bool> {
    let roots = db.watched_roots()?;
    if roots.is_empty() {
        return Ok(false);
    }
    let known = db.known_files()?;
    let mut changed = false;
    for root in roots {
        if !root.is_absolute() || !root.canonicalize().is_ok_and(|p| p == root) {
            continue;
        }
        let files = pending(&root, &known);
        if !files.is_empty() {
            thread::sleep(Duration::from_millis(300));
        }
        for batch in files.chunks(64) {
            let paths = batch
                .iter()
                .filter(|(p, t)| {
                    stamp(p) == Some(*t)
                        && p.canonicalize()
                            .is_ok_and(|resolved| resolved == *p && resolved.starts_with(&root))
                })
                .filter_map(|(p, _)| p.to_str())
                .collect::<Vec<_>>();
            if !paths.is_empty() {
                scan_batch(binary, dir, db, &root, &paths, &Progress::default())?;
                changed = true;
            }
        }
        changed |= db.promote_survivors(&root)?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "pinned engine, generated files only"]
    fn additions_refresh_without_a_profile_or_audio_device() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let music = tmp.path().join("media");
        fs::create_dir_all(&music)?;
        let profile = tmp.path().join("state");
        let app = Runtime::open(false, Some(music.clone()), Some(profile.clone()))?;
        assert!(app.songs.is_empty());
        let album = music.join("夜");
        fs::create_dir_all(&album)?;
        silence(&album.join("song.WAV"))?;
        fs::write(album.join("song.lrc"), "[00:01.00]Start")?;
        fs::write(album.join("ignored.txt"), "test")?;
        let cancelled = Arc::new(Progress::default());
        cancelled.cancel();
        let empty = app.importer()(Some((vec![music.clone()], cancelled)))?.unwrap();
        assert!(empty.songs.is_empty());
        let update = app.importer()(None)?.expect("new track");
        assert_eq!(update.songs.len(), 1);
        assert!(update.lyrics.contains_key(&update.songs[0].id));
        assert!(app.importer()(None)?.is_none(), "unchanged file repeated");
        let progress = Arc::new(Progress::default());
        let refreshed = app.importer()(Some((vec![music.clone()], progress.clone())))?.unwrap();
        assert_eq!(progress.counts(), (1, 1));
        assert_eq!(refreshed.songs, update.songs);
        drop(app);
        let again = Runtime::open(false, None, Some(profile))?;
        fs::copy(album.join("song.WAV"), music.join("copy.wav"))?;
        let update = again.importer()(None)?.unwrap();
        assert_eq!(update.songs.len(), 1);
        let id = update.songs[0].id;
        assert_eq!(again.db.paths(id)?.len(), 2);
        fs::rename(album.join("song.WAV"), album.join("moved.wav"))?;
        let moved = again.importer()(None)?.unwrap();
        assert_eq!(moved.songs[0].id, id);
        let paths = again.db.paths(id)?;
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().all(|p| p.is_file()));
        let mut wav = fs::read(&paths[1])?;
        let new_len = wav.len() - 48000;
        wav.truncate(new_len);
        wav[4..8].copy_from_slice(&((new_len - 8) as u32).to_le_bytes());
        wav[40..44].copy_from_slice(&((new_len - 44) as u32).to_le_bytes());
        fs::write(&paths[1], wav)?;
        let split = again.importer()(None)?.unwrap();
        assert_eq!(split.songs.len(), 2);
        assert_eq!(again.db.paths(id)?, vec![paths[0].clone()]);
        assert!(again.importer()(None)?.is_none());
        Ok(())
    }
}
