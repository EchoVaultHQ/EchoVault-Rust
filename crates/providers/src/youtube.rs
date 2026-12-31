//! Anonymous, explicit searches only. The web API can change independently of the app.
use serde_json::{Value, json};
use std::collections::HashSet;
mod collections;
pub use collections::{Card, Detail, Kind, details, search_cards};

#[derive(Debug, Clone)]
pub struct Song {
    id: String,
    pub title: String,
    pub artist: String,
    pub artist_page: Option<Card>,
    pub album: String,
    pub time: String,
    thumbnail: Option<String>,
}
impl Song {
    #[cfg(feature = "fixtures")]
    pub fn fixture(i: usize) -> Self {
        Self {
            id: format!("fixture-{i:03}"),
            title: format!("Evening sky {}", i + 1),
            artist: "June Lake".into(),
            artist_page: Some(Card::fixture(Kind::Artist, "June Lake")),
            album: "Still Water".into(),
            time: "3:42".into(),
            thumbnail: None,
        }
    }
    pub fn source(&self) -> echovault_domain::SourceId {
        echovault_domain::SourceId::YouTube {
            video: self.id.clone(),
        }
    }
    pub fn artwork(&self) -> Option<Thumbnail> {
        self.thumbnail.clone().map(Thumbnail)
    }
    pub fn cover(&self) -> Option<Vec<u8>> {
        cover(self.thumbnail.as_deref()?)
    }
}
#[derive(Clone, Hash, PartialEq, Eq)]
pub struct Thumbnail(String);
fn cover(address: &str) -> Option<Vec<u8>> {
    let uri = url::Url::parse(address).ok()?;
    if uri.scheme() != "https"
        || !matches!(
            uri.host_str(),
            Some("lh3.googleusercontent.com" | "i.ytimg.com" | "lh3.ggpht.com")
        )
        || !uri.username().is_empty()
        || uri.password().is_some()
        || uri.port().is_some()
    {
        return None;
    }
    super::countries::client(5)
        .get(uri.as_str())
        .call()
        .ok()?
        .into_body()
        .into_with_config()
        .limit(512 * 1024)
        .read_to_vec()
        .ok()
}

fn column(row: &Value, index: usize) -> Option<String> {
    let runs = row["flexColumns"][index]
        .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")?
        .as_array()?;
    Some(
        runs.iter()
            .filter_map(|r| r["text"].as_str())
            .flat_map(str::chars)
            .filter(|c| !c.is_control())
            .take(256)
            .collect(),
    )
}
fn songs(data: &Value) -> Option<Vec<Song>> {
    let sections=data.pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .or_else(||data.pointer("/contents/sectionListRenderer/contents"))?.as_array()?;
    Some(tracks(sections, true, 50))
}
fn tracks(sections: &[Value], unique: bool, limit: usize) -> Vec<Song> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for section in sections {
        let Some(rows) = section
            .pointer("/musicShelfRenderer/contents")
            .or_else(|| section.pointer("/musicPlaylistShelfRenderer/contents"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for item in rows {
            let row = &item["musicResponsiveListItemRenderer"];
            let Some(id) = row
                .pointer("/playlistItemData/videoId").or_else(||row.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId"))
                .and_then(Value::as_str)
            else {
                continue;
            };
            let Some(title) = column(row, 0) else {
                continue;
            };
            if title.trim().is_empty()
                || id.len() != 11
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || (unique && !seen.insert(id))
            {
                continue;
            }
            let subtitle = column(row, 1).unwrap_or_default();
            let mut parts = subtitle.split(" • ").collect::<Vec<_>>();
            let mut time = if parts.last().is_some_and(|s| {
                s.contains(':') && s.bytes().all(|b| b.is_ascii_digit() || b == b':')
            }) {
                parts.pop().unwrap_or_default().to_string()
            } else {
                String::new()
            };
            if time.is_empty() {
                time=row.pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text/runs/0/text").and_then(Value::as_str).unwrap_or_default().chars().take(12).collect();
            }
            let album = if let Some(name) = column(row, 2).filter(|s| !s.is_empty()) {
                name
            } else if parts.len() > 1 {
                parts.pop().unwrap_or_default().to_string()
            } else {
                String::new()
            };
            let thumbnail = row
                .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                .and_then(Value::as_array)
                .and_then(|items| {
                    items
                        .iter()
                        .filter(|v| v["width"].as_u64().is_some_and(|w| w <= 512))
                        .max_by_key(|v| v["width"].as_u64())
                })
                .and_then(|v| v["url"].as_str())
                .map(str::to_owned);
            out.push(Song {
                id: id.to_owned(),
                title,
                artist: parts.join(" • "),
                artist_page: collections::artist_page(row),
                album,
                time,
                thumbnail,
            });
            if out.len() == limit {
                break;
            }
        }
        if out.len() == limit {
            break;
        }
    }
    out
}

fn version(html: &str) -> Option<&str> {
    let v = html
        .split_once("\"INNERTUBE_CLIENT_VERSION\"")?
        .1
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?
        .split_once('"')?
        .0;
    ((5..=48).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit() || b == b'.')).then_some(v)
}
pub fn search(query: &str, japanese: bool) -> Option<Vec<Song>> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return None;
    }
    let data = request(japanese, Some(query), "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D")?;
    songs(&data)
}
fn request(japanese: bool, query: Option<&str>, browse: &str) -> Option<Value> {
    request_page(japanese, query, browse, None)
}
fn request_page(
    japanese: bool,
    query: Option<&str>,
    browse: &str,
    continuation: Option<&str>,
) -> Option<Value> {
    let agent = super::countries::client(12);
    let browser = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
    let version = client_version(&agent, browser)?;
    let mut payload = json!({"context":{"client":{"clientName":"WEB_REMIX","clientVersion":version,"hl":if japanese {"ja"} else {"en"}}}});
    let endpoint = if let Some(q) = query {
        payload["query"] = json!(q);
        payload["params"] = json!(browse);
        "https://music.youtube.com/youtubei/v1/search?prettyPrint=false"
    } else {
        if let Some(token) = continuation {
            payload["continuation"] = json!(token);
        } else {
            payload["browseId"] = json!(browse);
        }
        "https://music.youtube.com/youtubei/v1/browse?prettyPrint=false"
    };
    let bytes = agent
        .post(endpoint)
        .header("Content-Type", "application/json")
        .header("Origin", "https://music.youtube.com")
        .header("User-Agent", browser)
        .send(payload.to_string().as_bytes())
        .ok()?
        .into_body()
        .into_with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

// Song, album and artist requests share only the public client version.
fn client_version(agent: &ureq::Agent, browser: &str) -> Option<String> {
    use std::{sync::Mutex, time::Instant};
    static CACHE: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    let mut cache = CACHE.lock().ok()?;
    if let Some((at, version)) = &*cache
        && at.elapsed().as_secs() < 1800
    {
        return Some(version.clone());
    }
    let html = agent
        .get("https://music.youtube.com/")
        .header("User-Agent", browser)
        .call()
        .ok()?
        .into_body()
        .into_with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .ok()?;
    let version = version(&html)?.to_owned();
    *cache = Some((Instant::now(), version.clone()));
    Some(version)
}

#[derive(Clone)]
pub struct Shelf {
    pub title: String,
    pub songs: Vec<Song>,
    pub cards: Vec<Card>,
}

fn shelves(data: &Value) -> Vec<Shelf> {
    let Some(sections)=data.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents").and_then(Value::as_array) else{return vec![]};
    let mut out = Vec::new();
    for section in sections {
        let shelf = &section["musicCarouselShelfRenderer"];
        let Some(title) = shelf
            .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title/runs/0/text")
            .and_then(Value::as_str)
        else {
            continue;
        };
        let Some(items) = shelf["contents"].as_array() else {
            continue;
        };
        let mut rows = Vec::new();
        for item in items.iter().take(12) {
            if item["musicResponsiveListItemRenderer"].is_object() {
                rows.push(item.clone());
                continue;
            }
            let card = &item["musicTwoRowItemRenderer"];
            let Some(video) = card
                .pointer("/navigationEndpoint/watchEndpoint/videoId")
                .and_then(Value::as_str)
            else {
                continue;
            };
            let col =
                |key: &str| json!({"musicResponsiveListItemFlexColumnRenderer":{"text":card[key]}});
            rows.push(json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":video},"flexColumns":[col("title"),col("subtitle")],"thumbnail":card["thumbnailRenderer"]}}));
        }
        let tracks = tracks(&[json!({"musicShelfRenderer":{"contents":rows}})], true, 12);
        let cards = collections::cards(std::slice::from_ref(section));
        if !tracks.is_empty() || !cards.is_empty() {
            out.push(Shelf {
                title: title.chars().take(128).collect(),
                songs: tracks,
                cards,
            })
        }
        if out.len() >= 4 {
            break;
        }
    }
    out
}
pub fn explore(japanese: bool) -> Vec<Shelf> {
    let mut out = vec![];
    for feed in ["FEmusic_home", "FEmusic_explore"] {
        if let Some(data) = request(japanese, None, feed) {
            out.extend(shelves(&data));
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "anonymous public metadata, no account or streams"]
    fn public_search_shape() {
        assert!(search("echovaultfixturex4287123", false).is_some());
        assert!(search("piano", false).is_some_and(|songs| !songs.is_empty()));
        assert!(!explore(false).is_empty());
    }
    #[test]
    fn validates_bootstrap() {
        assert_eq!(
            version(r#"{"INNERTUBE_CLIENT_VERSION": "1.20250101.01.00"}"#),
            Some("1.20250101.01.00")
        );
        assert_eq!(version(r#"{"INNERTUBE_CLIENT_VERSION":"bad/path"}"#), None);
    }
    #[test]
    fn ordered_unique_and_safe_links() {
        let row = |id: &str| json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":id},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"夜"},{"text":"空"}]}}}]}});
        let data = json!({"contents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"contents":[row("ab_cd-EF123"),row("ab_cd-EF123"),row("ab&cd-EF123"),row("01234567890")]}}]}}});
        let result = songs(&data).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].title, "夜空");
        assert_eq!(
            result[0].source(),
            echovault_domain::SourceId::YouTube {
                video: "ab_cd-EF123".into()
            }
        );
        assert!(songs(&json!({"error":{}})).is_none());
    }
}
