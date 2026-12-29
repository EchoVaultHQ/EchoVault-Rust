use super::*;
use echovault_providers::countries::{self, Match};
use echovault_storage::library::ArtistLocation;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Countries {
    enabled: bool,
    pub pending: bool,
    task: Option<Task<()>>,
    cache: BTreeMap<String, ArtistLocation>,
    pub groups: BTreeMap<[u8; 2], Vec<usize>>,
    centers: BTreeMap<String, [f32; 2]>,
    failed: bool,
}
impl Countries {
    pub fn load(player: &Runtime) -> Self {
        let enabled = player
            .db
            .preference("artistLookup", None)
            .ok()
            .flatten()
            .as_deref()
            == Some("1");
        let mut result = Self {
            enabled,
            pending: enabled,
            cache: player.db.artist_locations().unwrap_or_default(),
            centers: serde_json::from_str(include_str!("../assets/countries.json"))
                .expect("packaged country coordinates"),
            ..Default::default()
        };
        result.regroup(player);
        result
    }
    pub fn genres(&self, artist: &str) -> Vec<String> {
        self.cache
            .get(&artist.trim().to_lowercase())
            .map(|v| v.genres.clone())
            .unwrap_or_default()
    }
    fn regroup(&mut self, player: &Runtime) {
        self.groups.clear();
        for (i, s) in player.songs.iter().enumerate() {
            if let Some(place) = self.cache.get(&s.artist.trim().to_lowercase())
                && let Some(country) = &place.country
                && let Ok(code) = <[u8; 2]>::try_from(country.as_bytes())
            {
                self.groups.entry(code).or_default().push(i);
            }
        }
    }
}
impl Shell {
    fn consent(&mut self, value: bool, cx: &mut Context<Self>) {
        if self
            .player
            .db
            .preference("artistLookup", Some(if value { "1" } else { "0" }))
            .is_err()
        {
            self.player.error = Some("Could not change artist lookup".into());
            cx.notify();
            return;
        }
        self.countries.task.take();
        self.countries.enabled = value;
        self.countries.pending = value;
        self.countries.failed = false;
        if value {
            self.start_lookup(cx);
        }
        cx.notify();
    }
    fn store_places(&mut self, answers: BTreeMap<String, Match>, cx: &mut Context<Self>) {
        if !self.countries.enabled {
            return;
        }
        for (artist, found) in answers {
            let key = artist.trim().to_lowercase();
            if self.countries.cache.get(&key).is_some_and(|v| v.manual) {
                continue;
            }
            let data = ArtistLocation {
                country: found.country,
                genres: found.genres,
                manual: false,
            };
            if self.player.db.save_artist_location(&key, &data).is_ok() {
                self.countries.cache.insert(key, data);
            } else {
                self.countries.failed = true;
            }
        }
        self.countries.regroup(&self.player);
        if self.page == Page::Stats {
            self.insights = insights::Stats::read(&self.player, &self.countries);
        }
        cx.notify();
    }
    pub fn start_lookup(&mut self, cx: &mut Context<Self>) {
        self.countries.pending = false;
        if !self.countries.enabled || self.countries.task.is_some() {
            return;
        }
        let mut seen = BTreeSet::new();
        let names = self
            .player
            .songs
            .iter()
            .map(|s| s.artist.trim())
            .filter(|name| {
                let key = name.to_lowercase();
                !name.is_empty()
                    && name.len() <= 512
                    && !self.countries.cache.contains_key(&key)
                    && seen.insert(key)
            })
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if names.is_empty() {
            return;
        }
        if self.player.fixture {
            let data = names
                .into_iter()
                .enumerate()
                .map(|(n, s)| {
                    (
                        s,
                        Match {
                            country: Some(["JP", "BR", "IN"][n % 3].into()),
                            genres: vec![],
                        },
                    )
                })
                .collect();
            self.store_places(data, cx);
            return;
        }
        self.countries.task = Some(cx.spawn(async move |this, cx| {
            let mut failures = 0usize;
            let mut incomplete = false;
            'queue: for batch in names.chunks(50) {
                let group = batch.to_vec();
                let matches = cx
                    .background_executor()
                    .spawn(async move { countries::wikidata(&group) })
                    .await
                    .unwrap_or_default();
                let remaining = batch
                    .iter()
                    .filter(|s| !matches.contains_key(*s))
                    .cloned()
                    .collect::<Vec<_>>();
                if !matches.is_empty()
                    && this
                        .update(cx, |s, cx| s.store_places(matches, cx))
                        .is_err()
                {
                    return;
                }
                let mut responses = BTreeMap::new();
                for name in remaining {
                    cx.background_executor()
                        .timer(Duration::from_millis(1100))
                        .await;
                    let artist = name.clone();
                    let found = cx
                        .background_executor()
                        .spawn(async move { countries::musicbrainz(&artist) })
                        .await;
                    if let Some(found) = found {
                        failures = 0;
                        responses.insert(name, found);
                        if responses.len() == 5 {
                            let found = std::mem::take(&mut responses);
                            if this.update(cx, |s, cx| s.store_places(found, cx)).is_err() {
                                return;
                            }
                        }
                    } else {
                        incomplete = true;
                        failures += 1;
                        if failures >= 10 {
                            let _ = this.update(cx, |s, cx| s.store_places(responses, cx));
                            break 'queue;
                        }
                        let ms = [1500, 2000, 3000, 5000, 10000, 30000][(failures - 1).min(5)];
                        cx.background_executor()
                            .timer(Duration::from_millis(ms))
                            .await;
                    }
                }
                if !responses.is_empty()
                    && this
                        .update(cx, |s, cx| s.store_places(responses, cx))
                        .is_err()
                {
                    return;
                }
            }
            let _ = this.update(cx, |s, cx| {
                s.countries.failed |= incomplete;
                s.countries.task.take();
                cx.notify();
            });
        }));
    }
    pub fn lookup_switch(&self, cx: &mut Context<Self>, welcome: bool) -> Stateful<Div> {
        let enabled = self.countries.enabled;
        row()
            .id("artist-lookup")
            .cursor_pointer()
            .px_4()
            .py_2()
            .rounded_full()
            .bg(self.color(4))
            .text_color(self.color(0))
            .on_click(cx.listener(move |s, _, _, cx| s.consent(!enabled, cx)))
            .child(if welcome {
                self.tr("Add country data", "国情報を追加")
            } else if enabled {
                self.tr("On", "オン")
            } else {
                self.tr("Off", "オフ")
            })
    }
    pub fn consent_text(&self) -> Div {
        div().text_size(px(12.)).text_color(self.color(5)).child(self.tr(
            "To place artists on the map and fill in missing genres, EchoVault sends their names (nothing else) to Wikidata and MusicBrainz, two free open databases.",
            "アーティストを地図に表示し、不足しているジャンルを補うため、名前だけを公開データベース Wikidata と MusicBrainz に送信します。"))
    }
    pub fn country_map(&self, side: f32, cx: &mut Context<Self>) -> Div {
        let state = &self.countries;
        let mut world = div()
            .relative()
            .w(px(side))
            .h(px(side * 0.444))
            .flex_none()
            .child(
                svg()
                    .size_full()
                    .data(include_bytes!("../assets/land.svg"))
                    .text_color(self.color(3)),
            );
        let mut buttons = row()
            .absolute()
            .bottom_4()
            .left_4()
            .max_w(relative(0.7))
            .gap_1()
            .flex_wrap();
        for (i, (&code, tracks)) in state.groups.iter().enumerate() {
            let name = String::from_utf8_lossy(&code).to_string();
            let action = Intent::Go(Page::Country(code));
            if let Some(&[x, y]) = state.centers.get(&name) {
                world = world.child(
                    self.button(("map-dot", i), action, cx)
                        .absolute()
                        .left(px(x * side / 1000. - 14.))
                        .top(px(y * side / 1000. - 14.))
                        .size(px(28.))
                        .bg(self.color(4))
                        .text_color(self.color(0))
                        .text_size(px(11.))
                        .child(name.clone()),
                );
            }
            buttons = buttons.child(
                self.button(("country", i), action, cx)
                    .px_3()
                    .py_1()
                    .bg(self.color(2))
                    .child(format!("{name} · {}", tracks.len())),
            );
        }
        let mut view = col()
            .relative()
            .size_full()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(world)
            .child(buttons);
        if state.groups.is_empty() && !state.enabled {
            view=view.child(div().absolute().inset_0().flex().items_center().justify_center().child(self.card().items_center().w(px(400.)).max_w_full().gap_3().p_6().shadow_lg().text_center()
                .child(self.heading(self.tr("Welcome to map view!","マップビューへようこそ"),26.))
                .child(self.tr("To use the map, your artists need a country. Look up your whole library to add them.","地図を使うには、アーティストの国情報が必要です。ライブラリ全体を検索して追加します。"))
                .child(self.lookup_switch(cx,true)).child(self.consent_text())));
        } else if state.task.is_some() {
            view = view.child(
                self.note(self.tr(
                    "Putting your music on the map…",
                    "音楽を地図に配置しています…",
                ))
                .absolute()
                .left_4()
                .top_4(),
            );
        } else if state.failed {
            view = view.child(
                row()
                    .id("retry-map")
                    .absolute()
                    .top_4()
                    .left_4()
                    .cursor_pointer()
                    .bg(self.color(2))
                    .p_2()
                    .rounded_lg()
                    .child(self.tr("Try again", "再試行"))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.countries.failed = false;
                        s.start_lookup(cx);
                        cx.notify();
                    })),
            );
        } else if state.groups.is_empty() {
            view = view.child(
                self.note(self.tr(
                    "None of your artists could be matched to a country yet.",
                    "国を特定できたアーティストはまだありません。",
                ))
                .absolute(),
            );
        }
        view
    }
}

pub fn verify(stage: u8, frame: u8, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window,move|s,w,cx|{
        if frame<3{cx.notify();verify(stage,frame+1,w,cx);return;}
        match stage{
            0=>{assert!(!s.countries.enabled);s.act(Intent::Go(Page::Map),w);s.consent(true,cx);assert_eq!(s.countries.groups.len(),3);}
            1=>{capture(w,"countries");s.act(Intent::Go(Page::Country(*b"JP")),w);assert_eq!(s.filtered().len(),4);}
            2=>{s.consent(false,cx);assert_eq!(Countries::load(&s.player).groups.len(),3);s.act(Intent::Go(Page::Stats),w);s.act(Intent::Go(Page::Genre(0)),w);assert_eq!(s.filtered().len(),3);}
            3=>{println!("PASS opt-in, synthetic artist assignments, country and genre drill-down, opt-out and cache");w.remove_window();return;}
            _=>unreachable!()
        }
        cx.notify();verify(stage+1,0,w,cx);
    });
}
