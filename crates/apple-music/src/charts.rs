//! Apple Marketing Tools RSS. Public chart metadata only, never a playback source.
use serde_json::Value;
use std::time::Duration;
use url::Url;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Market {
    #[default]
    Us,
    In,
    Jp,
}
impl Market {
    pub fn code(self) -> &'static str {
        match self {
            Self::Us => "us",
            Self::In => "in",
            Self::Jp => "jp",
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Songs,
    Albums,
}
impl Kind {
    fn resource(self) -> &'static str {
        match self {
            Self::Songs => "songs",
            Self::Albums => "albums",
        }
    }
}
#[derive(Clone)]
pub struct Item {
    pub title: String,
    pub artist: String,
    pub genre: String,
    pub released: String,
    link: Url,
    artwork: Option<Url>,
}
impl Item {
    /// Apple song links carry the song id in the query. The path identifies
    /// the album, which must never be queued as a song.
    pub fn song(&self) -> Option<echovault_domain::SourceId> {
        let storefront = self.link.path_segments()?.next()?.to_owned();
        let song = self.link.query()?.strip_prefix("i=")?.to_owned();
        if song.len() > 20 {
            return None;
        }
        Some(echovault_domain::SourceId::Catalog { storefront, song })
    }
}
pub struct Chart {
    pub items: Vec<Item>,
    pub updated: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Unavailable,
    Invalid,
    RateLimited,
}
fn url(s: &str, artwork: bool) -> Option<Url> {
    let u = Url::parse(s).ok()?;
    let host = u.host_str()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || u.fragment().is_some()
    {
        return None;
    }
    if artwork {
        if !host.ends_with(".mzstatic.com")
            || !u.path().starts_with("/image/")
            || !u.path().ends_with(".jpg")
            || u.query().is_some()
        {
            return None;
        }
    } else {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
        let segments = u.path_segments()?.collect::<Vec<_>>();
        let [market, "album", slug, id] = segments.as_slice() else {
            return None;
        };
        if host != "music.apple.com"
            || market.len() != 2
            || !market.bytes().all(|b| b.is_ascii_lowercase())
            || slug.is_empty()
            || !digits(id)
            || u.query()
                .is_some_and(|q| !q.strip_prefix("i=").is_some_and(digits))
        {
            return None;
        }
    }
    Some(u)
}
fn parse(bytes: &[u8]) -> Result<Chart, Failure> {
    let raw: Value = serde_json::from_slice(bytes).map_err(|_| Failure::Invalid)?;
    let feed = &raw["feed"];
    let items = feed["results"]
        .as_array()
        .ok_or(Failure::Invalid)?
        .iter()
        .take(25)
        .filter_map(|v| {
            let clean = |s: &str| {
                s.chars()
                    .filter(|c| !c.is_control())
                    .take(200)
                    .collect::<String>()
            };
            Some(Item {
                title: clean(v["name"].as_str()?),
                artist: clean(v["artistName"].as_str()?),
                genre: clean(v["genres"][0]["name"].as_str().unwrap_or_default()),
                released: clean(v["releaseDate"].as_str().unwrap_or_default()),
                link: url(v["url"].as_str()?, false)?,
                artwork: v["artworkUrl100"].as_str().and_then(|s| url(s, true)),
            })
        })
        .collect::<Vec<_>>();
    if items.is_empty() {
        return Err(Failure::Invalid);
    }
    Ok(Chart {
        items,
        updated: feed["updated"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(48)
            .collect(),
    })
}
#[derive(Clone)]
pub struct Client(pub(crate) ureq::Agent);
impl Default for Client {
    #[expect(
        deprecated,
        reason = "Use the same rustls provider as the other public metadata client"
    )]
    fn default() -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(rustls::crypto::ring::default_provider().into())
            .build();
        Self(
            ureq::Agent::config_builder()
                .tls_config(tls)
                .https_only(true)
                .max_redirects(0)
                .timeout_global(Some(Duration::from_secs(15)))
                .user_agent("EchoVault/0.1 (https://github.com/EchoVaultHQ/EchoVault-Rust)")
                .build()
                .into(),
        )
    }
}
impl Client {
    fn request(&self, address: &str, mime: &str) -> Result<Vec<u8>, Failure> {
        let response =
            self.0
                .get(address)
                .header("Accept", mime)
                .call()
                .map_err(|err| match err {
                    ureq::Error::StatusCode(429) => Failure::RateLimited,
                    _ => Failure::Unavailable,
                })?;
        if !response.status().is_success() {
            return Err(Failure::Unavailable);
        }
        if !response
            .headers()
            .get("Content-Type")
            .and_then(|s| s.to_str().ok())
            .is_some_and(|v| {
                v.split(';')
                    .next()
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case(mime))
            })
        {
            return Err(Failure::Invalid);
        }
        response
            .into_body()
            .into_with_config()
            .limit(1024 * 1024)
            .read_to_vec()
            .map_err(|_| Failure::Invalid)
    }
    pub fn fetch(&self, market: Market, kind: Kind) -> Result<Chart, Failure> {
        let address = format!(
            "https://rss.marketingtools.apple.com/api/v2/{}/music/most-played/25/{}.json",
            market.code(),
            kind.resource()
        );
        parse(&self.request(&address, "application/json")?)
    }
    pub fn thumbnail(&self, item: &Item) -> Option<Vec<u8>> {
        self.request(item.artwork.as_ref()?.as_str(), "image/jpeg")
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_links_are_restricted() {
        for bad in [
            "http://music.apple.com/us/album/a/1",
            "https://music.apple.com.evil.test/us/album/a/1",
            "https://other@music.apple.com/us/album/a/1",
            "https://music.apple.com/us/album/a/1?redirect=outside",
            "https://music.apple.com/us/album/a/1?i=",
            "https://music.apple.com/us/album/a/1?i=2&i=3",
            "https://music.apple.com/account/album/a/1",
            "https://music.apple.com/us/album/a/1/redirect",
            "https://music.apple.com/us/album/a/1#fragment",
        ] {
            assert!(url(bad, false).is_none());
        }
        assert!(url("https://is1-ssl.mzstatic.com/image/a.m4a", true).is_none());
        assert!(url("https://is1-ssl.mzstatic.com/image/a.jpg", true).is_some());
    }
    #[test]
    fn chart_is_separate_from_authorization_and_playback() {
        let json = serde_json::json!({"feed":{"results":[{"name":"Test","artistName":"Fixture","url":"https://music.apple.com/us/album/example/1?i=2","artworkUrl100":"https://untrusted.test/image/a.jpg"},{"name":"Missing link"}]}});
        let chart = parse(&serde_json::to_vec(&json).unwrap()).unwrap();
        assert_eq!(chart.items.len(), 1);
        assert!(chart.items[0].artwork.is_none());
        assert_eq!(
            chart.items[0].song(),
            Some(echovault_domain::SourceId::Catalog {
                storefront: "us".into(),
                song: "2".into()
            })
        );
        let mut album = chart.items[0].clone();
        album.link.set_query(None);
        assert_eq!(album.song(), None);
        assert!(matches!(parse(b"{}"), Err(Failure::Invalid)));
    }
    #[test]
    #[ignore = "explicit public Apple Music chart metadata and artwork check"]
    fn public_chart_smoke() {
        let client = Client::default();
        for (market, kind) in [
            (Market::Us, Kind::Songs),
            (Market::Us, Kind::Albums),
            (Market::In, Kind::Songs),
            (Market::In, Kind::Albums),
            (Market::Jp, Kind::Songs),
            (Market::Jp, Kind::Albums),
        ] {
            let chart = client.fetch(market, kind).unwrap();
            assert!(!chart.items.is_empty());
            assert!(
                chart
                    .items
                    .iter()
                    .all(|s| s.song().is_some() == (kind == Kind::Songs))
            );
            let bytes = client.thumbnail(&chart.items[0]).expect("Apple artwork");
            assert!(bytes.starts_with(&[255, 216]));
            println!(
                "PASS {} {} {} metadata rows, JPEG thumbnail",
                market.code(),
                kind.resource(),
                chart.items.len()
            );
        }
    }
}
