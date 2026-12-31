//! Local catalog references. No credentials, Apple account data, URLs or media.
use super::{library::Library, *};
use echovault_domain::SourceId;

// Reserved namespace outside the two-letter Apple storefronts. Share the
// existing id sequence so edition IDs remain unique across remote providers.
const YOUTUBE: &str = "youtube";

pub(crate) fn upgrade(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog_songs(
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        storefront TEXT NOT NULL, song TEXT NOT NULL,
        title TEXT NOT NULL, artist TEXT NOT NULL,
        saved INTEGER NOT NULL CHECK(saved IN (0,1)),
        UNIQUE(storefront,song)) STRICT;
        PRAGMA user_version=8;",
    )?;
    tx.commit()?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogSong {
    pub id: i64,
    pub source: SourceId,
    pub title: String,
    pub artist: String,
    pub saved: bool,
}
impl Library {
    /// Queue-only references remain readable after a restart but do not enter Saved.
    pub fn catalog_songs(&self) -> Result<Vec<CatalogSong>> {
        let mut stmt = self.0.prepare(
            "SELECT id,storefront,song,title,artist,saved FROM catalog_songs ORDER BY id DESC",
        )?;
        Ok(stmt
            .query_map([], |row| {
                Ok(CatalogSong {
                    id: row.get(0)?,
                    source: if row.get::<_, String>(1)? == YOUTUBE {
                        SourceId::YouTube { video: row.get(2)? }
                    } else {
                        SourceId::Catalog {
                            storefront: row.get(1)?,
                            song: row.get(2)?,
                        }
                    },
                    title: row.get(3)?,
                    artist: row.get(4)?,
                    saved: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn remember_catalog_song(
        &self,
        source: &SourceId,
        title: &str,
        artist: &str,
        saved: Option<bool>,
    ) -> Result<CatalogSong> {
        let (storefront, song) = match source {
            SourceId::Catalog { storefront, song }
                if storefront.len() == 2
                    && storefront.bytes().all(|b| b.is_ascii_lowercase())
                    && !song.is_empty()
                    && song.len() <= 20
                    && song.bytes().all(|b| b.is_ascii_digit()) =>
            {
                (storefront.as_str(), song)
            }
            SourceId::YouTube { video }
                if saved.is_none() && source.check_scope(&Default::default()).is_ok() =>
            {
                (YOUTUBE, video)
            }
            _ => return Err("invalid catalog source".into()),
        };
        if title.trim().is_empty() {
            return Err("invalid catalog metadata".into());
        }
        let (id, saved) = self
            .0
            .prepare_cached(
                "INSERT INTO catalog_songs(storefront,song,title,artist,saved)
            VALUES(?1,?2,?3,?4,coalesce(?5,0))
            ON CONFLICT(storefront,song) DO UPDATE SET title=excluded.title,artist=excluded.artist,
            saved=coalesce(?5,catalog_songs.saved) RETURNING id,saved",
            )?
            .query_row(params![storefront, song, title, artist, saved], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
        Ok(CatalogSong {
            id,
            source: source.clone(),
            title: title.to_owned(),
            artist: artist.to_owned(),
            saved,
        })
    }
    /// Record a whole playback selection in one transaction, including repeats.
    pub fn remember_queue<'a>(
        &self,
        items: impl IntoIterator<Item = (SourceId, &'a str, &'a str)>,
    ) -> Result<Vec<CatalogSong>> {
        let tx = self.0.unchecked_transaction()?;
        let records = items
            .into_iter()
            .map(|(source, title, artist)| self.remember_catalog_song(&source, title, artist, None))
            .collect::<Result<Vec<_>>>()?;
        tx.commit()?;
        Ok(records)
    }
    pub fn prune_catalog(&mut self, queued: &std::collections::HashSet<SourceId>) -> Result<()> {
        let entries = self.catalog_songs()?;
        let tx = self.0.transaction()?;
        for s in entries
            .into_iter()
            .filter(|s| !s.saved && !queued.contains(&s.source))
        {
            tx.execute("DELETE FROM catalog_songs WHERE id=?1 AND saved=0", [s.id])?;
        }
        tx.commit()?;
        Ok(())
    }
}
#[test]
fn queue_batch_rolls_back_invalid_rows_and_preserves_repeats() -> Result<()> {
    let db = Library::open(std::path::Path::new(":memory:"))?;
    let row = (
        SourceId::YouTube {
            video: "fixture-001".into(),
        },
        "Title",
        "Artist",
    );
    assert!(
        db.remember_queue([
            row.clone(),
            (SourceId::Local { content: 1 }, "Local", "Artist")
        ])
        .is_err()
    );
    assert!(db.catalog_songs()?.is_empty());
    let queue = db.remember_queue([row.clone(), row])?;
    assert_eq!(queue.len(), 2);
    assert_eq!(queue[0].id, queue[1].id);
    Ok(())
}
#[test]
fn saved_and_queued_metadata_survive_independently() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(DATABASE);
    let db = Library::open(&path)?;
    let item = |market: &str| SourceId::Catalog {
        storefront: market.into(),
        song: "42".into(),
    };
    let us = db.remember_catalog_song(&item("us"), "Title", "Artist", Some(true))?;
    let jp = db.remember_catalog_song(&item("jp"), "Other", "Artist", None)?;
    let yt = SourceId::YouTube {
        video: "fixture-001".into(),
    };
    let record = db.remember_catalog_song(&yt, "Title", "Artist", None)?;
    assert_ne!(record.id, us.id);
    assert!(
        db.remember_catalog_song(&yt, "Title", "Artist", Some(true))
            .is_err()
    );
    assert_ne!(us.id, jp.id);
    assert_eq!(
        db.remember_catalog_song(&item("us"), "Title", "Artist", None)?,
        us
    );
    assert!(
        db.remember_catalog_song(&SourceId::Local { content: 42 }, "x", "", None)
            .is_err()
    );
    drop(db);
    let mut db = Library::open(&path)?;
    db.prune_catalog(&[item("jp"), yt].into())?;
    assert!(db.catalog_songs()?.contains(&record));
    db.prune_catalog(&[item("jp")].into())?;
    assert_eq!(db.catalog_songs()?.len(), 2);
    db.remember_catalog_song(&item("us"), "Title", "Artist", Some(false))?;
    db.prune_catalog(&[item("jp")].into())?;
    assert_eq!(db.catalog_songs()?, vec![jp]);
    Ok(())
}
