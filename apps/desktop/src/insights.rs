use super::*;
use std::collections::{BTreeMap, HashSet};
#[derive(Default)]
pub struct Stats {
    pub albums: usize,
    pub artists: usize,
    pub top: Vec<(usize, i64)>,
    seconds: u64,
    longest: Option<usize>,
    genres: Vec<(String, Vec<usize>)>,
    formats: Vec<(String, usize)>,
    dated: Vec<(u16, usize)>,
    failed: bool,
}
impl Stats {
    pub fn read(player: &Runtime) -> Self {
        let Ok(rows) = player.db.listening_facts() else {
            return Self {
                failed: true,
                ..Default::default()
            };
        };
        let mut stats = Self::default();
        let songs = &player.songs;
        let mut albums = BTreeMap::new();
        let mut artists = HashSet::new();
        let mut formats = BTreeMap::new();
        let mut genres = BTreeMap::<String, Vec<usize>>::new();
        let mut seconds = 0.;
        for fact in rows {
            let Ok(i) = songs.binary_search_by_key(&fact.id, |s| s.id) else {
                continue;
            };
            let s = &songs[i];
            if s.duration > 0. {
                seconds += s.duration;
                if stats.longest.is_none_or(|j| s.duration > songs[j].duration) {
                    stats.longest = Some(i);
                }
            }
            artists.insert(s.artist.trim().to_lowercase());
            if !s.album.is_empty() {
                let entry = albums.entry((fact.folder, &s.album)).or_insert(None);
                if entry.is_none() {
                    *entry = fact.year.map(|y| (y, i));
                }
            }
            for g in fact.genres {
                genres.entry(g).or_default().push(i);
            }
            let ext = s.audio.extension.to_ascii_uppercase();
            *formats
                .entry(if ext.is_empty() {
                    "Other".to_string()
                } else {
                    ext
                })
                .or_insert(0) += 1;
            if fact.plays > 0 {
                stats.top.push((i, fact.plays));
            }
        }
        stats.albums = albums.len();
        stats.artists = artists.len();
        stats.seconds = seconds.round() as u64;
        stats.dated = albums.into_values().flatten().collect();
        stats.dated.sort_unstable();
        stats.top.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| songs[a.0].title.cmp(&songs[b.0].title))
        });
        stats.top.truncate(5);
        stats.formats = formats.into_iter().collect();
        stats.formats.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        stats.genres = genres.into_iter().collect();
        stats
            .genres
            .sort_by_key(|(_, ids)| std::cmp::Reverse(ids.len()));
        stats
    }
}
impl Shell {
    pub fn stats_page(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let stats = &self.insights;
        let songs = &self.player.songs;
        let mut page = col()
            .gap_6()
            .child(self.heading(self.tr("Stats", "統計"), 46.));
        if stats.failed {
            return page.child(self.note(self.tr(
                "Could not load your library.",
                "ライブラリを読み込めませんでした。",
            )));
        }
        if songs.is_empty() {
            return page.child(self.note(self.tr("Your library is empty", "ライブラリは空です")));
        }
        let mut summary = row()
            .flex_wrap()
            .gap_6()
            .py_4()
            .border_y_1()
            .border_color(self.color(3));
        for (label, value) in [
            (self.tr("Total songs", "総曲数"), songs.len().to_string()),
            (self.tr("Albums", "アルバム"), stats.albums.to_string()),
            (
                self.tr("Artists", "アーティスト"),
                stats.artists.to_string(),
            ),
            (
                self.tr("Genres", "ジャンル"),
                stats.genres.len().to_string(),
            ),
            (
                self.tr("Playing time", "再生時間"),
                format!(
                    "{} h {} min",
                    stats.seconds / 3600,
                    stats.seconds % 3600 / 60
                ),
            ),
        ] {
            summary = summary.child(
                col()
                    .gap_1()
                    .child(self.note(label))
                    .child(self.heading(value, 26.)),
            );
        }
        if let Some(i) = stats.longest {
            let s = &songs[i];
            let sec = s.duration as u64;
            summary = summary.child(
                col()
                    .gap_1()
                    .min_w_0()
                    .child(self.note(self.tr("Longest track", "最長の曲")))
                    .child(
                        self.button("longest", Intent::Play(i), cx)
                            .gap_2()
                            .child(self.heading(s.title.clone(), 24.))
                            .child(self.note(format!("{}:{:02}", sec / 60, sec % 60))),
                    ),
            );
        }
        page = page.child(summary);
        let mut years = col()
            .gap_2()
            .child(self.heading(
                self.tr("Albums by release year", "リリース年別アルバム"),
                24.,
            ))
            .child(self.note(if self.ja {
                format!("{}枚中{}枚に発売年あり", stats.albums, stats.dated.len())
            } else {
                format!(
                    "{} of {} albums have a release year",
                    stats.dated.len(),
                    stats.albums
                )
            }));
        if stats.dated.is_empty() {
            years = years.child(self.note(self.tr(
                "No release years in your library",
                "発売年の情報がありません",
            )));
        } else {
            let mut dates = row()
                .id("years")
                .overflow_x_scroll()
                .w_full()
                .gap_2()
                .pb_2();
            for &(year, i) in stats.dated.iter().take(80) {
                dates = dates.child(
                    self.button(("dated", i), Intent::Go(Page::Album(i)), cx)
                        .flex_none()
                        .flex_col()
                        .rounded_lg()
                        .gap_1()
                        .child(self.cover(i, 78.))
                        .child(self.note(year.to_string())),
                );
            }
            years = years.child(dates);
        }
        let mut tags = row().gap_2().flex_wrap();
        for (n, (g, ids)) in stats.genres.iter().enumerate() {
            tags = tags.child(
                row()
                    .id(("genre", n))
                    .rounded_full()
                    .cursor_pointer()
                    .px_4()
                    .py_2()
                    .bg(self.color(2))
                    .text_size(px((14. + (ids.len() as f32).sqrt() * 3.).min(36.)))
                    .child(g.clone())
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.queue_from(s.insights.genres[n].1.clone(), 0, None);
                        cx.notify();
                    })),
            );
        }
        let genres = col()
            .flex_1()
            .gap_3()
            .child(self.heading(self.tr("Genres", "ジャンル"), 24.))
            .when(stats.genres.is_empty(), |d| {
                d.child(self.note(self.tr("No genre data", "ジャンル情報がありません")))
            })
            .child(tags);
        let mut side = col()
            .gap_2()
            .flex_1()
            .child(self.heading(self.tr("Most played", "よく再生した曲"), 24.));
        if stats.top.is_empty() {
            side = side.child(self.note(self.tr(
                "Play some songs from your library and they will show up here.",
                "再生した曲がここに表示されます。",
            )));
        }
        for (n, &(i, plays)) in stats.top.iter().enumerate() {
            side = side.child(
                self.button(("most", n), Intent::TopTrack(n), cx)
                    .justify_between()
                    .gap_2()
                    .py_1()
                    .child(div().flex_1().truncate().child(songs[i].title.clone()))
                    .child(self.note(songs[i].artist.clone()))
                    .child(self.note(plays.to_string())),
            );
        }
        side = side.child(self.heading(self.tr("Formats", "フォーマット"), 24.));
        for (name, n) in &stats.formats {
            side = side.child(
                row()
                    .gap_3()
                    .child(self.note(name.clone()))
                    .child(
                        div()
                            .flex_1()
                            .h(px(7.))
                            .bg(self.color(2))
                            .rounded_full()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(*n as f32 / songs.len() as f32))
                                    .bg(self.color(4))
                                    .rounded_full(),
                            ),
                    )
                    .child(self.note(n.to_string())),
            );
        }
        page.child(years).child(
            div()
                .flex()
                .when(width < 680., |d| d.flex_col())
                .gap_5()
                .child(genres)
                .child(side),
        )
    }
    pub fn map_view(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let side = width * (1. + self.nav.zoom as f32 * 0.25);
        let mut zoom = row()
            .absolute()
            .bottom_4()
            .right_4()
            .rounded_full()
            .bg(self.color(2));
        for (id, label, by) in [("zoom-out", "−", -1), ("zoom-in", "+", 1)] {
            zoom = zoom.child(
                row()
                    .id(id)
                    .justify_center()
                    .size(px(36.))
                    .cursor_pointer()
                    .child(label)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.nav.zoom = (s.nav.zoom + by).clamp(0, 6);
                        cx.notify();
                    })),
            );
        }
        col().relative().size_full().items_center().justify_center().overflow_hidden()
            .child(svg().data(include_bytes!("../assets/land.svg")).w(px(side)).h(px(side*0.444)).flex_none().text_color(self.color(3)))
            .child(div().absolute().inset_0().flex().items_center().justify_center().child(self.card().items_center().w(px(400.)).max_w_full().gap_3().p_6().shadow_lg().text_center()
                .child(self.heading(self.tr("Welcome to map view!","マップビューへようこそ"),26.))
                .child(self.tr("To use the map, your artists need a country. Look up your whole library to add them.","地図を使うには、アーティストの国情報が必要です。ライブラリ全体を検索して追加します。"))
                .child(self.button("countries",Intent::Tab(0),cx).px_4().py_2().bg(self.color(4)).text_color(self.color(0)).child(self.tr("Artist countries","アーティストの国")))
                .child(div().text_size(px(12.)).text_color(self.color(5)).child(self.tr("Artist lookup is unavailable in this build. No names are sent to Wikidata or MusicBrainz.","このバージョンではアーティスト名を Wikidata や MusicBrainz に送信しません。")))))
            .child(zoom)
    }
}
