use super::{library::Library, *};
use std::path::PathBuf;
impl Library {
    pub fn analyze_pending(
        &mut self,
        mut yield_to_player: impl FnMut() -> bool,
        mut scan: impl FnMut(&[String]) -> Result<(Vec<Value>, Value)>,
    ) -> Result<usize> {
        let mut stmt=self.0.prepare("SELECT id,file_path,folder_id,album,loudness_scanned_at IS NULL FROM tracks ORDER BY id")?;
        let mut groups = std::collections::BTreeMap::new();
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let album = row
                .get::<_, Option<String>>(3)?
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            let key = (
                row.get::<_, Option<i64>>(2)?,
                album.is_empty().then_some(id),
                album,
            );
            let (needed, paths) = groups.entry(key).or_insert((false, Vec::new()));
            *needed |= row.get::<_, bool>(4)?;
            paths.push(row.get::<_, String>(1)?);
        }
        drop(rows);
        drop(stmt);
        let mut count = 0;
        for (needed, paths) in groups.into_values() {
            if !needed {
                continue;
            }
            if yield_to_player() {
                break;
            }
            let (events, done) = scan(&paths)?;
            if yield_to_player() {
                break;
            }
            let tx = self.0.transaction()?;
            let album = &done["album"];
            let common = album["replaygain_gain_db"]
                .as_f64()
                .zip(album["peak"].as_f64().filter(|p| *p > 0.));
            let mut seen = std::collections::HashSet::new();
            for e in &events {
                let path = e["path"].as_str().ok_or("invalid analysis path")?;
                if !paths.iter().any(|s| s == path) || !seen.insert(path) {
                    return Err("unexpected analysis".into());
                }
                let l = &e["loudness"];
                let peak = l["true_peak"]
                    .as_f64()
                    .or_else(|| l["sample_peak"].as_f64())
                    .filter(|p| *p > 0.);
                let m = l["integrated_lufs"]
                    .as_f64()
                    .zip(l["replaygain_gain_db"].as_f64())
                    .zip(peak);
                let a = m.and(common);
                tx.execute("UPDATE tracks SET loudness_lufs=?,track_gain_db=?,track_peak=?,album_gain_db=?,album_peak=?,loudness_scanned_at=datetime('now') WHERE file_path=?",params![m.map(|x|x.0.0),m.map(|x|x.0.1),m.map(|x|x.1),a.map(|x|x.0),a.map(|x|x.1),path])?;
            }
            if seen.len() != paths.len() {
                return Err("incomplete group".into());
            }
            if yield_to_player() {
                break;
            }
            tx.commit()?;
            count += seen.len();
        }
        Ok(count)
    }

    pub fn queue_input(&self, allowed: &Path, input: &Path) -> Result<i64> {
        let input = input.canonicalize()?;
        if !input.starts_with(allowed.canonicalize()?) || !input.is_file() {
            return Err("unauthorized input".into());
        }
        let name = input.to_str().ok_or("non-UTF8 path")?;
        self.0
            .execute("INSERT OR IGNORE INTO jobs(input) VALUES(?)", [name])?;
        Ok(self
            .0
            .query_row("SELECT id FROM jobs WHERE input=?", [name], |r| r.get(0))?)
    }
    pub fn paused(&self) -> Result<Vec<(i64, PathBuf)>> {
        Ok(self
            .0
            .prepare("SELECT id,input FROM jobs WHERE output IS NULL ORDER BY id")?
            .query_map([], |r| {
                Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?)))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn finish_job(&mut self, job: i64, output: &Path, hash: &str) -> Result<bool> {
        let path = output.canonicalize()?;
        let name = path.to_str().ok_or("invalid output")?;
        if hash.is_empty() || !path.is_file() || path.extension().is_none_or(|e| e != "flac") {
            return Err("invalid output".into());
        }
        let tx = self.0.transaction()?;
        if tx.execute(
            "UPDATE jobs SET output=? WHERE id=? AND input<>? AND output IS NULL",
            params![name, job, name],
        )? == 0
        {
            return Ok(false);
        }
        let parent = path.parent().and_then(Path::to_str).ok_or("no folder")?;
        tx.execute("INSERT OR IGNORE INTO folders(path) VALUES(?)", [parent])?;
        tx.execute("INSERT INTO tracks(folder_id,file_path,title,content_hash,isEnhanced,file_size) SELECT id,?,?,?,?,? FROM folders WHERE path=?",params![name,path.file_stem().unwrap().to_string_lossy(),hash,1,i64::try_from(path.metadata()?.len())?,parent])?;
        tx.commit()?;
        Ok(true)
    }
}

#[test]
fn measured_or_silent_and_paused() -> Result<()> {
    let mut db = Library::open(Path::new(":memory:"))?;
    db.0.execute_batch("INSERT INTO tracks(file_path,album) VALUES('a','Record'),('b','record')")?;
    assert_eq!(db.analyze_pending(|| true, |_| panic!())?, 0);
    let n=db.analyze_pending(||false,|paths|{
 assert_eq!(paths.len(),2);
 Ok((vec![json!({"path":"a","loudness":{"integrated_lufs":-15,"replaygain_gain_db":-3,"true_peak":0.9}}),json!({"path":"b","loudness":null})],json!({"album":{"peak":0.95,"replaygain_gain_db":-2}})))
 })?;
    assert_eq!(n, 2);
    assert!(
        db.0.prepare("SELECT 1 FROM tracks WHERE album_gain_db=-2 AND track_gain_db=-3")?
            .exists([])?
    );
    assert!(db.0.prepare("SELECT 1 FROM tracks WHERE file_path='b' AND loudness_scanned_at IS NOT NULL AND track_gain_db IS NULL")?.exists([])?);
    assert_eq!(db.analyze_pending(|| false, |_| panic!())?, 0);
    Ok(())
}
