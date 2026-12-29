//! Authorized Apple Music metadata only. No stream, key or web session access.
use crate::charts::Client;
use serde_json::Value;
use std::sync::Arc;

const ORIGIN: &str = "https://api.music.apple.com";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Developer,
    Authorization,
    RateLimited,
    Offline,
    Invalid,
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Songs,
    Albums,
    Artists,
    Playlists,
}
impl Section {
    pub fn path(self) -> &'static str {
        match self {
            Self::Songs => "songs",
            Self::Albums => "albums",
            Self::Artists => "artists",
            Self::Playlists => "playlists",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub section: Section,
    path: String,
}
impl List {
    pub fn new(section: Section) -> Self {
        Self {
            section,
            path: format!("/v1/me/library/{}", section.path()),
        }
    }
    pub fn tracks(&self, item: &Item) -> Option<Self> {
        if !matches!(self.section, Section::Albums | Section::Playlists) || !valid_id(&item.id) {
            return None;
        }
        Some(Self {
            section: Section::Songs,
            path: format!("{}/{}/tracks", self.path, item.id),
        })
    }
    fn page(&self, offset: usize) -> Cursor {
        Cursor {
            list: self.clone(),
            offset,
        }
    }
    pub fn first(&self) -> Cursor {
        self.page(0)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    list: List,
    offset: usize,
}
impl Cursor {
    fn url(&self) -> String {
        format!("{ORIGIN}{}?limit=25&offset={}", self.list.path, self.offset)
    }
}
#[derive(Clone)]
pub struct Item {
    id: String,
    pub name: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: Option<u64>,
    pub catalog_id: Option<String>,
}
pub struct Page {
    pub items: Vec<Item>,
    pub next: Option<Cursor>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id != "."
        && id != ".."
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
}
fn clean(s: &Value) -> String {
    s.as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}
fn parse(cursor: &Cursor, value: &Value) -> Result<Page, Failure> {
    let data = value["data"].as_array().ok_or(Failure::Invalid)?;
    if data.len() > 100 {
        return Err(Failure::Invalid);
    }
    let items = data
        .iter()
        .filter_map(|entry| {
            let kind = entry["type"].as_str()?;
            if kind.strip_prefix("library-").unwrap_or(kind) != cursor.list.section.path() {
                return None;
            }
            let id = entry["id"].as_str()?;
            if !valid_id(id) {
                return None;
            }
            let a = &entry["attributes"];
            let name = clean(&a["name"]);
            if name.trim().is_empty() {
                return None;
            }
            let catalog_id = if cursor.list.section == Section::Songs {
                a["playParams"]["catalogId"]
                    .as_str()
                    .or_else(|| (kind == "songs").then_some(id))
                    .filter(|s| {
                        !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())
                    })
                    .map(str::to_owned)
            } else {
                None
            };
            Some(Item {
                id: id.to_owned(),
                name,
                artist: clean(&a["artistName"]),
                album: clean(&a["albumName"]),
                duration_ms: a["durationInMillis"].as_u64(),
                catalog_id,
            })
        })
        .collect::<Vec<_>>();
    if !data.is_empty() && items.is_empty() {
        return Err(Failure::Invalid);
    }
    // Never follow a server-provided URL with account headers. Retain only a
    // forward offset on this exact collection, then rebuild the URL ourselves.
    let next = match &value["next"] {
        Value::Null => None,
        Value::String(path) => {
            let (base, query) = path.split_once('?').ok_or(Failure::Invalid)?;
            if base != cursor.list.path || data.is_empty() {
                return Err(Failure::Invalid);
            }
            let mut offsets =
                url::form_urlencoded::parse(query.as_bytes()).filter(|(key, _)| key == "offset");
            let offset = offsets
                .next()
                .and_then(|(_, v)| v.parse::<usize>().ok())
                .ok_or(Failure::Invalid)?;
            if offsets.next().is_some() || offset <= cursor.offset {
                return Err(Failure::Invalid);
            }
            Some(cursor.list.page(offset))
        }
        _ => return Err(Failure::Invalid),
    };
    Ok(Page { items, next })
}
fn response_error(status: u16) -> Failure {
    match status {
        401 => Failure::Developer,
        403 => Failure::Authorization,
        429 => Failure::RateLimited,
        500..=599 => Failure::Offline,
        _ => Failure::Unavailable,
    }
}
fn storefront(value: &Value) -> Result<String, Failure> {
    value["data"][0]["id"]
        .as_str()
        .filter(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_lowercase()))
        .map(str::to_owned)
        .ok_or(Failure::Invalid)
}

/// Opaque credentials, kept out of view state, diagnostics and serialized snapshots.
pub struct Credentials {
    developer: String,
    user: String,
}
impl Credentials {
    pub fn developer_valid(s: &str) -> bool {
        s.len() <= 4096
            && s.split('.').count() == 3
            && s.split('.').all(|p| {
                !p.is_empty()
                    && p.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            })
    }
    pub fn user_valid(user: &str) -> bool {
        (16..=8192).contains(&user.len()) && user.bytes().all(|b| b.is_ascii_graphic())
    }
    pub fn new(developer: String, user: String) -> Result<Self, Failure> {
        if !Self::developer_valid(&developer) {
            return Err(Failure::Developer);
        }
        if !Self::user_valid(&user) {
            return Err(Failure::Authorization);
        }
        Ok(Self { developer, user })
    }
    fn get(&self, client: &Client, url: &str) -> Result<Value, Failure> {
        let response = client
            .0
            .get(url)
            .header("Accept", "application/json")
            .header("Authorization", format!("Bearer {}", self.developer))
            .header("Music-User-Token", self.user.as_str())
            .call()
            .map_err(|err| match err {
                ureq::Error::StatusCode(code) => response_error(code),
                _ => Failure::Offline,
            })?;
        if !response.status().is_success() {
            return Err(response_error(response.status().as_u16()));
        }
        let bytes = response
            .into_body()
            .into_with_config()
            .limit(4 * 1024 * 1024)
            .read_to_vec()
            .map_err(|_| Failure::Invalid)?;
        serde_json::from_slice(&bytes).map_err(|_| Failure::Invalid)
    }
    pub fn verify(self) -> Result<Session, Failure> {
        let http = Client::default();
        let market = storefront(&self.get(&http, "https://api.music.apple.com/v1/me/storefront")?)?;
        Ok(Session {
            market,
            http,
            grant: Arc::new(self),
        })
    }
}
#[derive(Clone)]
pub struct Session {
    pub market: String,
    http: Client,
    grant: Arc<Credentials>,
}
impl Session {
    pub fn fetch(&self, page: &Cursor) -> Result<Page, Failure> {
        parse(page, &self.grant.get(&self.http, &page.url())?)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn authorization_inputs_cannot_inject_markup_or_headers() {
        for invalid in ["", "a..b", "a.b.c.d", "a.b.c\"", "a.b.<tag>", "a.b.c\n"] {
            assert!(!Credentials::developer_valid(invalid));
        }
        assert!(!Credentials::user_valid("configuration-failed\r\n"));
        assert!(!Credentials::user_valid("short"));
        assert!(!Credentials::user_valid(&"x".repeat(8193)));
    }
    #[test]
    fn same_collection_pagination_preserves_uploads() {
        let first = List::new(Section::Songs).first();
        let mut value = json!({"data":[
      {"id":"i.local","type":"library-songs","attributes":{"name":"Upload"}},
      {"id":"i.matched","type":"library-songs","attributes":{"name":"Matched","artistName":"Artist","playParams":{"catalogId":"42"}}}
    ],"next":"/v1/me/library/songs?offset=25&limit=25"});
        let page = parse(&first, &value).unwrap();
        assert_eq!(page.items[0].catalog_id, None);
        assert_eq!(page.items[1].catalog_id.as_deref(), Some("42"));
        let next = page.next.unwrap();
        assert_eq!(
            next.url(),
            "https://api.music.apple.com/v1/me/library/songs?limit=25&offset=25"
        );
        assert!(parse(&next, &value).is_err());
        for invalid in [
            "https://example.org/x?offset=2",
            "/v1/me/library/albums?offset=2",
            "/v1/me/library/songs?offset=2&offset=5",
            "/v1/me/library/songs?offset=-1",
        ] {
            value["next"] = json!(invalid);
            assert!(parse(&first, &value).is_err());
        }
    }
    #[test]
    fn restricted_detail_and_errors() {
        let list = List::new(Section::Playlists);
        let page=parse(&list.first(),&json!({"data":[{"id":"p.test","type":"library-playlists","attributes":{"name":"Mix"}}]})).unwrap();
        assert_eq!(
            list.tracks(&page.items[0]).unwrap().first().url(),
            "https://api.music.apple.com/v1/me/library/playlists/p.test/tracks?limit=25&offset=0"
        );
        assert!(!valid_id("../me"));
        assert!(storefront(&json!({"data":[{"id":"XX"}]})).is_err());
        assert_eq!(response_error(403), Failure::Authorization);
        assert_eq!(response_error(401), Failure::Developer);
        assert_eq!(response_error(429), Failure::RateLimited);
        assert_eq!(response_error(503), Failure::Offline);
    }
}
