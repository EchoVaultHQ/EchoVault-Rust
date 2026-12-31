//! Read-only country and genre lookups. Callers own consent, pacing and caching.
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Match {
    pub country: Option<String>,
    pub genres: Vec<String>,
}
fn code(s: &str) -> Option<String> {
    (s.len() == 2
        && s.bytes().all(|b| b.is_ascii_uppercase())
        && !matches!(s, "XE" | "XW" | "XU" | "XC" | "XG"))
    .then(|| s.to_owned())
}
fn style(s: &str) -> String {
    let s = s.trim().strip_suffix(" music").unwrap_or(s.trim());
    s.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
fn variants(name: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for part in [name, name.split(',').next().unwrap_or(name).trim()] {
        if part.is_empty() {
            continue;
        }
        out.insert(part.to_owned());
        out.insert(part.replace('-', "–"));
        let mut spaced = String::new();
        for c in part.chars() {
            if spaced.ends_with('.') && !c.is_whitespace() {
                spaced.push(' ');
            }
            spaced.push(c);
        }
        out.insert(spaced);
    }
    out
}
fn query(names: &[String]) -> String {
    let terms = names
        .iter()
        .flat_map(|s| variants(s))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|s| format!("{}@en", Value::String(s)))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"SELECT ?name ?item ?born ?citizen ?genre WHERE {{
 VALUES ?name {{ {terms} }}
 ?item rdfs:label|skos:altLabel ?name .
 FILTER EXISTS {{ ?item wdt:P434|wdt:P1902|wdt:P2850 [] }}
 OPTIONAL {{ ?item wdt:P19|wdt:P740 ?place . ?place wdt:P17/wdt:P297 ?born }}
 OPTIONAL {{ ?item wdt:P27|wdt:P495 ?state . ?state wdt:P297 ?citizen }}
 OPTIONAL {{ ?item wdt:P136/rdfs:label ?genre . FILTER(LANG(?genre)="en") }}
}}"#
    )
}
fn agreement(names: &[String], answer: &Value) -> Option<BTreeMap<String, Match>> {
    let rows = answer["results"]["bindings"].as_array()?;
    let mut output = BTreeMap::new();
    for name in names {
        let alternatives = variants(name);
        let mut ids = BTreeMap::new();
        let mut genres = BTreeSet::new();
        for row in rows {
            if !alternatives.contains(row["name"]["value"].as_str()?) {
                continue;
            }
            let (born, citizen) = ids
                .entry(row["item"]["value"].as_str()?)
                .or_insert_with(|| (BTreeSet::new(), BTreeSet::new()));
            born.extend(row["born"]["value"].as_str().and_then(code));
            citizen.extend(row["citizen"]["value"].as_str().and_then(code));
            if let Some(s) = row["genre"]["value"].as_str().filter(|s| !s.is_empty()) {
                genres.insert(style(s));
            }
        }
        let countries = ids
            .into_values()
            .flat_map(|(a, b)| if a.is_empty() { b } else { a })
            .collect::<BTreeSet<_>>();
        if countries.len() == 1 {
            output.insert(
                name.clone(),
                Match {
                    country: countries.into_iter().next(),
                    genres: genres.into_iter().take(3).collect(),
                },
            );
        }
    }
    Some(output)
}
fn brainz(name: &str, answer: &Value) -> Option<Match> {
    let records = answer["artists"].as_array()?;
    let key = name.trim().to_lowercase();
    let same = |n: &Value| n.as_str().is_some_and(|s| s.to_lowercase() == key);
    let score = |r: &Value| r["score"].as_u64().unwrap_or(0);
    let mut hits = records
        .iter()
        .filter(|r| score(r) >= 90 && same(&r["name"]))
        .collect::<Vec<_>>();
    if hits.is_empty() {
        hits.extend(records.iter().filter(|r| {
            score(r) >= 75
                && r["aliases"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| same(&x["name"])))
        }));
    }
    let Some(&best) = hits.iter().max_by_key(|r| score(r)) else {
        return Some(Match::default());
    };
    if hits
        .iter()
        .any(|r| score(r) == score(best) && r["country"] != best["country"])
    {
        return Some(Match::default());
    }
    let mut tags = best["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let n = t["count"].as_u64()?;
            let s = t["name"].as_str()?;
            (n > 0
                && [
                    "pop",
                    "rock",
                    "hop",
                    "rap",
                    "jazz",
                    "classical",
                    "soundtrack",
                    "electro",
                    "dance",
                    "house",
                    "techno",
                    "folk",
                    "soul",
                    "metal",
                    "ambient",
                    "funk",
                    "disco",
                    "reggae",
                    "indie",
                    "blues",
                    "opera",
                    "country",
                    "r&b",
                    "filmi",
                    "carnatic",
                    "hindustani",
                ]
                .iter()
                .any(|g| s.contains(g)))
            .then(|| (n, style(s)))
        })
        .collect::<Vec<_>>();
    tags.sort_by_key(|t| std::cmp::Reverse(t.0));
    Some(Match {
        country: best["country"].as_str().and_then(code),
        genres: tags.into_iter().take(3).map(|t| t.1).collect(),
    })
}

#[expect(
    deprecated,
    reason = "ring supports these HTTPS endpoints without an additional native toolchain. Revisit the provider before release."
)]
pub(crate) fn client(seconds: u64) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(rustls::crypto::ring::default_provider().into())
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .user_agent("EchoVault/0.1 (https://github.com/EchoVaultHQ/EchoVault-Rust)")
        .build()
        .into()
}
pub fn wikidata(names: &[String]) -> Option<BTreeMap<String, Match>> {
    if names.is_empty() || names.len() > 50 {
        return None;
    }
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("query", &query(names))
        .finish();
    let response = client(60)
        .post("https://query.wikidata.org/sparql")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/sparql-results+json")
        .send(body.as_bytes())
        .ok()?;
    let bytes = response
        .into_body()
        .into_with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    agreement(names, &serde_json::from_slice(&bytes).ok()?)
}
pub fn musicbrainz(name: &str) -> Option<Match> {
    let quoted = name.replace('\\', "\\\\").replace('"', "\\\"");
    let query = format!(r#"artist:"{quoted}" OR alias:"{quoted}""#);
    let response = client(10)
        .get("https://musicbrainz.org/ws/2/artist")
        .query("query", query)
        .query("fmt", "json")
        .query("limit", "5")
        .call()
        .ok()?;
    let bytes = response
        .into_body()
        .into_with_config()
        .limit(512 * 1024)
        .read_to_vec()
        .ok()?;
    brainz(name, &serde_json::from_slice(&bytes).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn disambiguate_country_and_normalize_genres() {
        let a = json!({"item":{"value":"a"},"name":{"value":"A. B."},"born":{"value":"IN"},"citizen":{"value":"GB"},"genre":{"value":"folk music"}});
        let b = json!({"item":{"value":"b"},"name":{"value":"A.B."},"born":{"value":"FR"}});
        let names = ["A.B.".into()];
        let results = agreement(&names, &json!({"results":{"bindings":[a]}})).unwrap();
        assert_eq!(results["A.B."].country.as_deref(), Some("IN"));
        assert_eq!(results["A.B."].genres, ["Folk"]);
        assert!(
            agreement(&names, &json!({"results":{"bindings":[a,b]}}))
                .unwrap()
                .is_empty()
        );
        assert!(query(&["A\"B".into()]).contains(r#"A\"B"#));
    }
    #[test]
    fn exact_then_alias_skip_ties_and_unknown_codes() {
        let a = json!({"score":92,"country":"JP","name":"Haru","tags":[{"name":"ambient","count":2},{"name":"seen live","count":6}]});
        let b = json!({"score":92,"country":"BR","name":"Haru"});
        assert_eq!(
            brainz("haru", &json!({"artists":[a,b]})),
            Some(Match::default())
        );
        assert_eq!(
            brainz("haru", &json!({"artists":[a]})).unwrap().genres,
            ["Ambient"]
        );
        assert_eq!(
            brainz(
                "夜",
                &json!({"artists":[{"score":77,"aliases":[{"name":"夜"}],"country":"JP"}]})
            )
            .unwrap()
            .country
            .as_deref(),
            Some("JP")
        );
        assert!(code("XW").is_none());
        assert!(brainz("unavailable", &json!({})).is_none());
    }
}
