//! Public browse endpoints only. Never follow a response URL or persist a request token.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Album,
    Artist,
    Playlist,
}

#[derive(Clone, Debug)]
pub struct Card {
    id: String,
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    thumbnail: Option<String>,
}
impl Card {
    pub fn key(&self) -> &str {
        &self.id
    }
    pub fn artwork(&self) -> Option<Thumbnail> {
        self.thumbnail.clone().map(Thumbnail)
    }
    pub fn cover(&self) -> Option<Vec<u8>> {
        cover(self.thumbnail.as_deref()?)
    }
    #[cfg(feature = "fixtures")]
    pub fn fixture(kind: Kind, title: &str) -> Self {
        Self {
            id: format!("fixture-{kind:?}"),
            kind,
            title: title.to_owned(),
            subtitle: "June Lake".into(),
            thumbnail: None,
        }
    }
}

pub struct Detail {
    pub tracks: Vec<Song>,
    pub related: Vec<Card>,
}

fn text(run: &Value) -> String {
    run["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["text"].as_str())
        .flat_map(str::chars)
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}

pub(super) fn artist_page(row: &Value) -> Option<Card> {
    let runs = row
        .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs")?
        .as_array()?;
    runs.iter().find_map(|run| {
        let id = run
            .pointer("/navigationEndpoint/browseEndpoint/browseId")?
            .as_str()?;
        if !id.starts_with("UC") || !valid_id(id) {
            return None;
        }
        let title: String = run["text"]
            .as_str()?
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect();
        if title.trim().is_empty() {
            return None;
        }
        Some(Card {
            id: id.to_owned(),
            kind: Kind::Artist,
            title,
            subtitle: String::new(),
            thumbnail: None,
        })
    })
}
fn valid_id(id: &str) -> bool {
    id.len() <= 160
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
fn card(item: &Value) -> Option<Card> {
    let (row, title, subtitle, thumb) = if let Some(row) = item.get("musicTwoRowItemRenderer") {
        (
            row,
            text(&row["title"]),
            text(&row["subtitle"]),
            &row["thumbnailRenderer"],
        )
    } else {
        let row = item.get("musicResponsiveListItemRenderer")?;
        (
            row,
            column(row, 0)?,
            column(row, 1).unwrap_or_default(),
            &row["thumbnail"],
        )
    };
    let endpoint=row.pointer("/navigationEndpoint/browseEndpoint")
        .or_else(||row.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/browseEndpoint"))?;
    let id = endpoint["browseId"].as_str()?;
    if title.trim().is_empty() || !valid_id(id) {
        return None;
    }
    let kind = if id.starts_with("MPRE") {
        Kind::Album
    } else if id.starts_with("UC") {
        Kind::Artist
    } else if id.starts_with("VL") {
        Kind::Playlist
    } else {
        return None;
    };
    let thumbnail = thumb
        .pointer("/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| v["width"].as_u64().is_some_and(|w| w <= 512))
        .max_by_key(|v| v["width"].as_u64())
        .and_then(|v| v["url"].as_str())
        .map(str::to_owned);
    Some(Card {
        id: id.to_owned(),
        kind,
        title,
        subtitle,
        thumbnail,
    })
}
pub(super) fn cards(sections: &[Value]) -> Vec<Card> {
    let mut seen = HashSet::new();
    sections
        .iter()
        .filter_map(|s| {
            s.pointer("/musicShelfRenderer/contents")
                .or_else(|| s.pointer("/musicCarouselShelfRenderer/contents"))?
                .as_array()
        })
        .flatten()
        .filter_map(card)
        .filter(|entry| seen.insert(entry.id.clone()))
        .take(24)
        .collect()
}
pub fn search_cards(query: &str, japanese: bool, kind: Kind) -> Vec<Card> {
    let filter = match kind {
        Kind::Album => "EgWKAQIYAWoKEAkQBRAKEAMQBA%3D%3D",
        Kind::Artist => "EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D",
        Kind::Playlist => return vec![],
    };
    if query.trim().is_empty() || query.chars().count() > 200 {
        return vec![];
    }
    let Some(data) = request(japanese, Some(query), filter) else {
        return vec![];
    };
    let Some(sections)=data.pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents").and_then(Value::as_array) else{return vec![]};
    cards(sections)
        .into_iter()
        .filter(|c| c.kind == kind)
        .take(10)
        .collect()
}
fn parse_detail(data: &Value, entry: &Card) -> Option<Detail> {
    let sections=data.pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents")
        .or_else(||data.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"))?.as_array()?;
    let mut songs = tracks(sections, false, 500);
    if entry.kind == Kind::Artist {
        for song in &mut songs {
            if song.artist.is_empty() {
                song.artist = entry.title.clone();
            }
        }
    }
    if entry.kind == Kind::Album {
        let artist=data.pointer("/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/0/musicResponsiveHeaderRenderer/straplineTextOne").map(text).unwrap_or_default();
        for song in &mut songs {
            song.album = entry.title.clone();
            if song.artist.is_empty() {
                song.artist = artist.clone()
            }
            if song.thumbnail.is_none() {
                song.thumbnail = entry.thumbnail.clone()
            }
        }
    }
    let related = cards(sections)
        .into_iter()
        .filter(|card| card.key() != entry.key())
        .collect();
    Some(Detail {
        tracks: songs,
        related,
    })
}
fn continuation(rows: &[Value], shelf: &Value) -> Option<String> {
    let token = rows
        .last()
        .and_then(|v| {
            v.pointer("/continuationItemRenderer/continuationEndpoint/continuationCommand/token")
        })
        .or_else(|| shelf.pointer("/continuations/0/nextContinuationData/continuation"))?
        .as_str()?;
    (!token.is_empty() && token.len() <= 16384 && !token.chars().any(char::is_control))
        .then(|| token.to_owned())
}

fn playlist_pages(
    data: &Value,
    detail: &mut Detail,
    mut fetch: impl FnMut(&str) -> Option<Value>,
) -> Option<()> {
    let sections=data.pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents")
        .or_else(||data.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"))?.as_array()?;
    let Some(shelf) = sections.iter().find_map(|s| {
        s.get("musicPlaylistShelfRenderer")
            .or_else(|| s.get("musicShelfRenderer"))
    }) else {
        return Some(());
    };
    let mut next = continuation(shelf["contents"].as_array()?, shelf);
    let mut seen = HashSet::new();
    // Match the reference cap, including the initial page. Repeated songs are
    // valid queue occurrences. A repeated cursor is a malformed response.
    for _ in 1..50 {
        let Some(token) = next.take() else { break };
        if !seen.insert(token.clone()) {
            return None;
        }
        let page = fetch(&token)?;
        let shelf = &page["continuationContents"]["musicPlaylistShelfContinuation"];
        let rows = shelf["contents"].as_array().or_else(|| {
            page["onResponseReceivedActions"]
                .as_array()?
                .iter()
                .find_map(|action| {
                    action
                        .pointer("/appendContinuationItemsAction/continuationItems")?
                        .as_array()
                })
        })?;
        next = continuation(rows, shelf);
        let section = json!({"musicPlaylistShelfRenderer":{"contents":rows}});
        detail.tracks.extend(tracks(&[section], false, 500));
    }
    Some(())
}

pub fn details(entry: &Card, japanese: bool) -> Option<Detail> {
    let data = request(japanese, None, &entry.id)?;
    let mut detail = parse_detail(&data, entry)?;
    if entry.kind == Kind::Playlist {
        playlist_pages(&data, &mut detail, |token| {
            request_page(japanese, None, "", Some(token))
        })?;
    }
    Some(detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "anonymous public metadata only"]
    fn guest_browse_metadata() {
        for kind in [Kind::Album, Kind::Artist] {
            let entries = search_cards("piano", false, kind);
            assert!(!entries.is_empty(), "no {kind:?} cards");
            let detail = details(&entries[0], false).expect("valid browse shape");
            assert!(
                !detail.tracks.is_empty(),
                "no {kind:?} tracks, related count {}",
                detail.related.len()
            );
        }
    }
    #[test]
    fn continuations_preserve_order_and_refuse_cycles() {
        let next = json!({"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":"next"}}}});
        let row = json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":"fixture-001"},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Rain"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"June","navigationEndpoint":{"browseEndpoint":{"browseId":"UCabc"}}}]}}}]}});
        let data = json!({"contents":{"twoColumnBrowseResultsRenderer":{"secondaryContents":{"sectionListRenderer":{"contents":[{"musicPlaylistShelfRenderer":{"contents":[row,next]}}]}}}}});
        let entry=card(&json!({"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"List"}]},"navigationEndpoint":{"browseEndpoint":{"browseId":"VLtest"}}}})).unwrap();
        let mut detail = parse_detail(&data, &entry).unwrap();
        assert_eq!(
            detail.tracks[0].artist_page.as_ref().unwrap().key(),
            "UCabc"
        );
        playlist_pages(&data,&mut detail,|token|{
            assert_eq!(token,"next");
            Some(json!({"onResponseReceivedActions":[{"appendContinuationItemsAction":{"continuationItems":[row]}}]}))
        }).unwrap();
        assert_eq!(detail.tracks.len(), 2);
        assert_eq!(detail.tracks[0].source(), detail.tracks[1].source());
        assert!(playlist_pages(&data,&mut detail,|_|Some(json!({"continuationContents":{"musicPlaylistShelfContinuation":{"contents":[next]}}}))).is_none());
    }
    #[test]
    fn album_preserves_repeats_and_rejects_invalid_ids() {
        let item = |id: &str| json!({"musicTwoRowItemRenderer":{"title":{"runs":[{"text":"夜"}]},"thumbnailRenderer":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[]}}},"navigationEndpoint":{"browseEndpoint":{"browseId":id}}}});
        assert!(card(&item("MPRE/../invalid")).is_none());
        let album = card(&item("MPREtest")).unwrap();
        let row = json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":"fixture-001"},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Rain"}]}}}],"fixedColumns":[{"musicResponsiveListItemFixedColumnRenderer":{"text":{"runs":[{"text":"2:03"}]}}}]}});
        let data = json!({"contents":{"twoColumnBrowseResultsRenderer":{"secondaryContents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"contents":[row,row]}}]}}}}});
        let detail = parse_detail(&data, &album).unwrap();
        assert_eq!(detail.tracks.len(), 2);
        assert_eq!(detail.tracks[0].album, "夜");
        assert_eq!(detail.tracks[1].time, "2:03");
    }
}
