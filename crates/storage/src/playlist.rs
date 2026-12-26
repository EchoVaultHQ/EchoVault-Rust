use super::{library::Library, *};
use echovault_domain::{Account, SourceId};
use rusqlite::OptionalExtension;

pub(crate) fn upgrade(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch("CREATE TABLE occurrences(id INTEGER PRIMARY KEY AUTOINCREMENT,playlist INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,source TEXT NOT NULL,added TEXT) STRICT;
 CREATE INDEX member ON occurrences(playlist,source);
 INSERT INTO occurrences(playlist,source,added) SELECT playlist_id,json_object('Local',json_object('content',track_id)),added_at FROM playlist_tracks ORDER BY added_at,track_id DESC;
 PRAGMA user_version=3;")?;
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub cover: Option<String>,
}
impl Library {
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        Ok(self
            .0
            .prepare("SELECT id,name,cover FROM playlists ORDER BY created_at DESC,id DESC")?
            .query_map([], |r| {
                Ok(Playlist {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    cover: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn create_list(&self, name: &str) -> Result<i64> {
        if name.trim().is_empty() {
            return Err("empty name".into());
        }
        self.0.execute(
            "INSERT INTO playlists(name,created_at) VALUES(?,datetime('now'))",
            [name.trim()],
        )?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn update_list(&self, id: i64, name: &str, cover: Option<&str>) -> Result<()> {
        if name.trim().is_empty()
            || self.0.execute(
                "UPDATE playlists SET name=?,cover=? WHERE id=?",
                params![name.trim(), cover, id],
            )? != 1
        {
            return Err("invalid playlist".into());
        }
        Ok(())
    }
    pub fn delete_list(&mut self, id: i64) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM playlist_tracks WHERE playlist_id=?", [id])?;
        tx.execute("DELETE FROM playlists WHERE id=?", [id])?;
        tx.commit()?;
        Ok(())
    }
    pub fn members(&self, id: i64, account: &Account) -> Result<Vec<(i64, SourceId)>> {
        let mut items = vec![];
        let mut stmt = self.0.prepare(
            "SELECT id,source FROM occurrences WHERE playlist=? ORDER BY added DESC,id DESC",
        )?;
        let mut rows = stmt.query([id])?;
        while let Some(r) = rows.next()? {
            let source: SourceId = serde_json::from_str(&r.get::<_, String>(1)?)?;
            if source.check_scope(account).is_ok() {
                items.push((r.get(0)?, source));
            }
        }
        Ok(items)
    }
    pub fn add(&self, id: i64, source: &SourceId, account: &Account, repeat: bool) -> Result<i64> {
        source
            .check_scope(account)
            .map_err(|_| "unavailable account")?;
        if let SourceId::Local { content } = source
            && !self
                .0
                .prepare("SELECT 1 FROM tracks WHERE id=?")?
                .exists([i64::try_from(*content)?])?
        {
            return Err("unknown track".into());
        }
        let encoded = serde_json::to_string(source)?;
        if !repeat
            && let Some(existing) = self
                .0
                .query_row(
                    "SELECT id FROM occurrences WHERE playlist=? AND source=? LIMIT 1",
                    params![id, encoded],
                    |r| r.get(0),
                )
                .optional()?
        {
            return Ok(existing);
        }
        self.0.execute(
            "INSERT INTO occurrences(playlist,source,added) VALUES(?,?,datetime('now'))",
            params![id, encoded],
        )?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn remove_member(&self, list: i64, item: i64, account: &Account) -> Result<()> {
        if !self.members(list, account)?.iter().any(|(n, _)| *n == item) {
            return Err("unavailable item".into());
        }
        self.0.execute(
            "DELETE FROM occurrences WHERE playlist=? AND id=?",
            params![list, item],
        )?;
        Ok(())
    }
    pub fn like(&self, id: i64, value: bool) -> Result<()> {
        if self
            .0
            .execute("UPDATE tracks SET isLiked=? WHERE id=?", params![value, id])?
            != 1
        {
            return Err("unknown track".into());
        }
        Ok(())
    }
    pub fn profile(&self) -> Result<(String, Option<String>)> {
        Ok(self
            .0
            .query_row(
                "SELECT coalesce(username,''),avatar_path FROM profile WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or_default())
    }
    pub fn set_profile(&self, name: &str, avatar: Option<&str>) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO profile VALUES(1,?,?)",
            params![name, avatar],
        )?;
        Ok(())
    }
}

#[test]
fn isolated_playlist() -> Result<()> {
    use echovault_domain::AccountId;
    let mut db = Library::open(Path::new(":memory:"))?;
    db.0.execute("INSERT INTO tracks(id,file_path) VALUES(5,'test')", [])?;
    db.like(5, true)?;
    let list = db.create_list("音楽")?;
    db.update_list(list, "夜", Some("generated"))?;
    assert_eq!(db.playlists()?[0].name, "夜");
    let a = Account::Ready {
        id: AccountId(1),
        storefront: "jp".into(),
    };
    let local = SourceId::Local { content: 5 };
    let apple = SourceId::Library {
        account: AccountId(1),
        item: "song".into(),
    };
    let first = db.add(list, &local, &a, false)?;
    assert_eq!(first, db.add(list, &local, &a, false)?);
    assert_ne!(first, db.add(list, &local, &a, true)?);
    let other = db.add(list, &apple, &a, true)?;
    assert_eq!(db.members(list, &a)?.len(), 3);
    assert_eq!(db.members(list, &Account::SignedOut)?.len(), 2);
    assert!(db.remove_member(list, other, &Account::SignedOut).is_err());
    db.remove_member(list, first, &a)?;
    db.delete_list(list)?;
    assert!(db.members(list, &a)?.is_empty());
    db.set_profile("夜", Some("synthetic.png"))?;
    db.set_profile("雨", None)?;
    assert_eq!(db.profile()?, ("雨".into(), None));
    Ok(())
}
