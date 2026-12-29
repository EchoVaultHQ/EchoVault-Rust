//! Library and Artists share track indices. The runtime's song vector stays in SQLite ID order.
use super::*;
use echovault_storage::library::Song;
use icu_collator::{
    Collator, CollatorPreferences,
    options::{CollatorOptions, Strength},
    preferences::CollationNumericOrdering,
};
use icu_normalizer::DecomposingNormalizer;
use std::collections::{HashMap, HashSet};

const ALBUM_SORT: [&str; 3] = ["recent", "az", "artist"];
const ARTIST_SORT: [&str; 3] = ["name", "tracks", "recent"];

#[derive(Default)]
struct Group {
    cover: usize,
    latest: i64,
    ids: Vec<usize>,
    albums: usize,
    seconds: f64,
    lossy: usize,
}
impl Group {
    fn push(&mut self, i: usize, song: &Song) {
        self.latest = self.latest.max(song.id);
        self.ids.push(i);
        self.seconds += song.duration.max(0.);
        self.lossy += usize::from(matches!(
            song.audio.extension.as_str(),
            "mp3" | "aac" | "ogg" | "opus"
        ));
    }
}
#[derive(Default)]
struct Groups {
    entries: Vec<Group>,
    index: HashMap<String, usize>,
    order: Vec<usize>,
    sort: usize,
}
impl Groups {
    fn add(&mut self, label: &str, i: usize, song: &Song) {
        if label.is_empty() {
            return;
        }
        let n = *self.index.entry(label.to_string()).or_insert_with(|| {
            let n = self.entries.len();
            self.order.push(n);
            self.entries.push(Group {
                cover: i,
                ..Default::default()
            });
            n
        });
        self.entries[n].push(i, song);
    }
    fn arrange(&mut self, songs: &[Song], artist: bool, sort: usize) {
        self.sort = sort;
        let mut options = CollatorOptions::default();
        options.strength = Some(Strength::Primary);
        let mut prefs = CollatorPreferences::default();
        prefs.numeric_ordering = Some(CollationNumericOrdering::True);
        let collator = Collator::try_new(prefs, options).expect("bundled ICU collation");
        self.order.sort_unstable();
        self.order.sort_by(|&a, &b| {
            let (a, b) = (&self.entries[a], &self.entries[b]);
            let (left, right) = (&songs[a.ids[0]], &songs[b.ids[0]]);
            let names = || collator.compare(&left.artist, &right.artist);
            match (artist, sort) {
                (true, 1) => b.ids.len().cmp(&a.ids.len()).then_with(names),
                (true, 2) => b.latest.cmp(&a.latest).then_with(names),
                (true, _) | (false, 2) => names(),
                (false, 1) => collator.compare(&left.album, &right.album),
                _ => b.latest.cmp(&a.latest),
            }
        });
    }
}

pub(super) struct Browse {
    albums: Groups,
    artists: Groups,
    pub titles: Vec<usize>,
    pub menu: bool,
    scroll: UniformListScrollHandle,
    detail: ListState,
    tint: Rgba,
}
fn artist_key(s: &str) -> String {
    s.replace('.', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn letter(s: &str) -> char {
    DecomposingNormalizer::new_nfd()
        .normalize(s.trim())
        .chars()
        .next()
        .filter(char::is_ascii_alphabetic)
        .map_or('#', |c| c.to_ascii_uppercase())
}
fn duration(seconds: f64) -> String {
    let m = (seconds / 60.).round() as u64;
    if m < 60 {
        format!("{m} min")
    } else {
        format!("{} h {} min", m / 60, m % 60)
    }
}
impl Browse {
    pub fn load(player: &Runtime) -> Self {
        let saved = |key, options: [&str; 3]| {
            let value = player.db.preference(key, None).ok().flatten();
            options
                .iter()
                .position(|s| Some(*s) == value.as_deref())
                .unwrap_or(0)
        };
        let mut result = Self::build(
            &player.songs,
            saved("libraryAlbumSort", ALBUM_SORT),
            saved("artistsSort", ARTIST_SORT),
        );
        for group in result
            .albums
            .entries
            .iter_mut()
            .chain(&mut result.artists.entries)
        {
            if let Some(&i) = group
                .ids
                .iter()
                .find(|&&i| player.images.contains_key(&player.songs[i].id))
            {
                group.cover = i;
            }
        }
        result
    }
    fn build(songs: &[Song], album_sort: usize, artist_sort: usize) -> Self {
        let mut titles: Vec<_> = (0..songs.len()).collect();
        titles.sort_by_cached_key(|&i| songs[i].title.to_ascii_lowercase());
        let mut albums = Groups::default();
        let mut artists = Groups::default();
        for &i in &titles {
            let s = &songs[i];
            albums.add(&s.album, i, s);
            artists.add(&artist_key(&s.artist), i, s);
        }
        for g in &mut artists.entries {
            g.ids.sort_by_key(|&i| (&songs[i].album, &songs[i].title));
            g.albums = g
                .ids
                .iter()
                .map(|&i| &songs[i].album)
                .filter(|name| !name.is_empty())
                .collect::<HashSet<_>>()
                .len();
        }
        albums.arrange(songs, false, album_sort);
        artists.arrange(songs, true, artist_sort);
        Self {
            albums,
            artists,
            titles,
            menu: false,
            scroll: UniformListScrollHandle::new(),
            tint: rgb(0x787878),
            detail: ListState::new(0, ListAlignment::Top, px(300.)),
        }
    }
    fn groups(&self, artist: bool) -> &Groups {
        if artist { &self.artists } else { &self.albums }
    }
    fn group(&self, songs: &[Song], page: Page) -> Option<&Group> {
        match page {
            Page::Album(i) => self
                .albums
                .entries
                .get(*self.albums.index.get(&songs.get(i)?.album)?),
            Page::Artist(i) => self
                .artists
                .entries
                .get(*self.artists.index.get(&artist_key(&songs.get(i)?.artist))?),
            _ => None,
        }
    }
    pub fn tracks(&self, songs: &[Song], page: Page) -> Option<&[usize]> {
        self.group(songs, page).map(|g| g.ids.as_slice())
    }
    pub fn jump(&self, row: usize) {
        self.scroll.scroll_to_item_strict(row, ScrollStrategy::Top);
    }
    pub fn reset(&mut self) {
        self.scroll = UniformListScrollHandle::new();
        self.menu = false;
    }
}

fn format_summary(songs: &[Song], ids: &[usize], mixed: &str) -> String {
    let mut known = ids.iter().filter_map(|&i| home::describe(&songs[i]));
    let Some(first) = known.next() else {
        return String::new();
    };
    let mut same = first.detail.contains("bit");
    for fmt in known {
        if fmt.codec != first.codec {
            return mixed.to_owned();
        }
        same &= first.detail == fmt.detail;
    }
    if same {
        format!("{} · {}", first.codec, first.detail)
    } else {
        first.codec.to_string()
    }
}

impl Shell {
    pub fn sort_grid(&mut self, choice: usize) {
        if choice >= 3 {
            return;
        }
        let artists = self.page == Page::Artists;
        let (groups, key, choices) = if artists {
            (&mut self.browse.artists, "artistsSort", ARTIST_SORT)
        } else {
            (&mut self.browse.albums, "libraryAlbumSort", ALBUM_SORT)
        };
        groups.arrange(&self.player.songs, artists, choice);
        self.browse.reset();
        if self
            .player
            .db
            .preference(key, Some(choices[choice]))
            .is_err()
        {
            self.player.error = Some(
                self.tr("Unable to save sort order", "並べ替えを保存できません")
                    .into(),
            );
        }
    }
    pub fn play_group(&mut self, page: Page, shuffle: bool) {
        let Some(ids) = self.browse.tracks(&self.player.songs, page) else {
            return;
        };
        if ids.is_empty() {
            return;
        }
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let start = if shuffle {
            seed as usize % ids.len()
        } else {
            0
        };
        self.queue_from(ids.to_vec(), start, None);
        if shuffle && self.player.error.is_none() {
            self.player.send(Command::Shuffle(Some(seed)));
        }
    }
    fn sort_labels(&self) -> [&'static str; 3] {
        if self.page == Page::Artists {
            [
                self.tr("Name", "名前"),
                self.tr("Most tracks", "曲数が多い順"),
                self.tr("Recently added", "最近追加"),
            ]
        } else {
            [
                self.tr("Recently added", "最近追加"),
                "A–Z",
                self.tr("Artist", "アーティスト"),
            ]
        }
    }
    fn albums_label(&self, n: usize) -> String {
        if self.ja {
            format!("{n} 枚のアルバム")
        } else {
            format!("{n} album{}", if n == 1 { "" } else { "s" })
        }
    }
    fn artist_meta(&self, g: &Group, detail: bool) -> String {
        let mut parts = vec![self.count_label(g.ids.len())];
        if g.albums > 0 {
            parts.insert(usize::from(!detail), self.albums_label(g.albums));
        }
        if detail && g.seconds > 0. {
            parts.push(duration(g.seconds));
        }
        if g.lossy > 0 || detail {
            parts.push(
                if g.lossy == 0 {
                    self.tr("Lossless", "ロスレス")
                } else if g.lossy == g.ids.len() {
                    self.tr("Lossy", "非可逆")
                } else {
                    self.tr("Mixed formats", "形式が混在")
                }
                .into(),
            );
        }
        parts.join(" · ")
    }
    fn grid_tile(&self, g: &Group, artists: bool, side: f32, cx: &mut Context<Self>) -> Div {
        let first = g.ids[0];
        let songs = &self.player.songs;
        let label = if artists {
            &songs[first].artist
        } else {
            &songs[first].album
        };
        let target = if artists {
            Page::Artist(first)
        } else {
            Page::Album(first)
        };
        let button = row()
            .id(("hover-play", first))
            .absolute()
            .right_2()
            .bottom_2()
            .size(px(40.))
            .rounded_full()
            .justify_center()
            .bg(self.color(9))
            .opacity(0.)
            .group_hover("browse-tile", |style| style.opacity(1.))
            .shadow_md()
            .child(
                svg()
                    .data(icons::PLAY.as_bytes())
                    .size(px(20.))
                    .text_color(self.color(10)),
            )
            .on_click(cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                s.act(Intent::PlayGroup(target, false), w);
                cx.notify();
            }));
        let mut tile = col()
            .id(("entity", first))
            .group("browse-tile")
            .cursor_pointer()
            .flex_none()
            .w(px(side + if artists { 0. } else { 24. }))
            .gap_1()
            .rounded(px(16.))
            .when(!artists, |d| d.p_3().hover(|s| s.bg(self.color(2))))
            .child(
                div()
                    .size(px(side))
                    .relative()
                    .child(self.cover(g.cover, side))
                    .child(button),
            )
            .on_click(cx.listener(move |s, _, w, cx| {
                s.act(Intent::Go(target), w);
                cx.notify();
            }));
        if artists {
            tile = tile
                .child(self.heading(label.clone(), 22.).mt_2().w_full())
                .child(
                    self.note(self.artist_meta(g, false))
                        .font_family("Geist Mono")
                        .text_size(px(12.))
                        .w_full(),
                );
        } else {
            let tag = format_summary(songs, &g.ids, self.tr("Mixed formats", "形式が混在"));
            tile = tile
                .child(
                    div()
                        .w_full()
                        .mt_1()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label.clone()),
                )
                .child(self.note(self.byline(first)).w_full().text_size(px(12.)))
                .child(
                    self.note(tag)
                        .h(px(17.))
                        .w_full()
                        .font_family("Geist Mono")
                        .text_size(px(12.)),
                );
        }
        div().flex_none().child(tile)
    }
    pub fn grid_page(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let artist = self.page == Page::Artists;
        let groups = self.browse.groups(artist);
        let total = groups.order.len();
        let songs = self.player.songs.len();
        let meta = if total == 0 {
            String::new()
        } else if artist {
            if self.ja {
                format!("{total} 人のアーティスト")
            } else {
                format!("{total} artist{}", if total == 1 { "" } else { "s" })
            }
        } else {
            format!("{} · {}", self.albums_label(total), self.count_label(songs))
        };
        let title = if artist {
            self.tr("Artists", "アーティスト")
        } else {
            self.tr("Library", "ライブラリ")
        };
        let labels = self.sort_labels();
        let header = row()
            .px_6()
            .pt_3()
            .pb_4()
            .items_end()
            .gap_3()
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(self.heading(title, ((width + 88.) * 0.034).clamp(32., 48.)))
                    .child(
                        self.note(meta)
                            .font_family("Geist Mono")
                            .text_size(px(12.))
                            .text_color(self.color(8)),
                    ),
            )
            .child(
                self.button("sort-select", Intent::SortMenu, cx)
                    .gap_3()
                    .px_4()
                    .h(px(36.))
                    .bg(self.color(2))
                    .border_1()
                    .border_color(self.color(6))
                    .child(labels[groups.sort])
                    .child("⌄"),
            );
        let mut body = col().relative().size_full().pt_6().gap_4().child(header);
        if songs == 0 || artist && total == 0 {
            let (headline, text, cta) = if artist {
                (
                    self.tr("No artists yet", "アーティストがまだありません"),
                    self.tr(
                        "Add a music folder and your artists will appear here.",
                        "音楽フォルダーを追加すると、ここに表示されます。",
                    ),
                    self.tr("Add music folder", "音楽フォルダーを追加"),
                )
            } else {
                (
                    self.tr("Your library is empty", "ライブラリが空です"),
                    self.tr(
                        "Add a folder to start building your collection.",
                        "フォルダを追加してコレクションを作りましょう。",
                    ),
                    self.tr("Add a Folder", "フォルダを追加"),
                )
            };
            body = body.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(self.heading(headline, 28.))
                    .child(self.note(text))
                    .child(
                        self.button("add-media", Intent::Go(Page::Media), cx)
                            .px_4()
                            .h(px(42.))
                            .bg(self.color(9))
                            .text_color(self.color(10))
                            .child(cta),
                    ),
            );
        } else if total > 0 {
            let letters = artist && groups.sort == 0 && total > 40;
            let gap = if artist { 12. } else { 4. };
            let inset = if artist { 24. } else { 12. };
            let inner = width - 2. - 2. * inset - if letters { 26. } else { 0. };
            let cols = (((inner + gap) / (176. + gap)) as usize).max(1);
            let side = ((inner + gap) / cols as f32 - gap - if artist { 0. } else { 24. }).max(48.);
            let grid = uniform_list(
                if artist {
                    "artists-grid"
                } else {
                    "albums-grid"
                },
                total.div_ceil(cols),
                cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                    let groups = s.browse.groups(artist);
                    range
                        .map(|n| {
                            let mut line = row().gap(px(gap)).pb(px(gap));
                            for &index in groups.order.iter().skip(n * cols).take(cols) {
                                line = line.child(s.grid_tile(
                                    &groups.entries[index],
                                    artist,
                                    side,
                                    cx,
                                ));
                            }
                            line
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.browse.scroll)
            .flex_1()
            .min_w_0()
            .h_full();
            let mut area = row().flex_1().min_h_0().px(px(inset)).child(grid);
            if letters {
                let mut seen = HashSet::new();
                let mut rail = col().id("letters").h_full().overflow_y_scroll().w(px(26.));
                for (n, &index) in groups.order.iter().enumerate() {
                    let c = letter(&self.player.songs[groups.entries[index].ids[0]].artist);
                    if seen.insert(c) {
                        rail = rail.child(
                            self.button(("letter", n), Intent::Jump(n / cols), cx)
                                .h(px(20.))
                                .flex_none()
                                .text_size(px(12.))
                                .child(c.to_string()),
                        );
                    }
                }
                area = area.child(rail);
            }
            body = body.child(area);
        }
        if self.browse.menu {
            let mut menu = self
                .card()
                .bg(self.color(2))
                .absolute()
                .right_6()
                .top(px(112.))
                .p_1()
                .shadow_lg();
            for (n, text) in labels.into_iter().enumerate() {
                menu = menu.child(
                    self.button(("sort", n), Intent::Sort(n), cx)
                        .h(px(34.))
                        .rounded_md()
                        .gap_2()
                        .px_3()
                        .justify_start()
                        .child(if n == groups.sort { "✓" } else { "  " })
                        .child(text),
                );
            }
            body = body.child(menu);
        }
        body
    }

    pub fn enter_detail(&mut self) {
        if let Some(g) = self.browse.group(&self.player.songs, self.page) {
            let image = self
                .player
                .images
                .get(&self.player.songs[g.cover].id)
                .or_else(|| {
                    self.player
                        .fixture
                        .then(|| &self.art[g.cover % self.art.len()])
                });
            let row_count = g.ids.len() + 1;
            self.browse.tint = image
                .and_then(|i| i.as_bytes(0))
                .and_then(vibrant)
                .unwrap_or(rgb(0x787878));
            self.browse.detail = ListState::new(row_count, ListAlignment::Top, px(350.));
        }
    }
    pub fn detail_page(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let page = self.page;
        if self.browse.group(&self.player.songs, page).is_none() {
            return col()
                .p_6()
                .child(self.note(self.tr("No results", "結果がありません")));
        }
        let rows = list(
            self.browse.detail.clone(),
            cx.processor(move |s, n: usize, _, cx| {
                let Some(g) = s.browse.group(&s.player.songs, page) else {
                    return div().into_any_element();
                };
                if n == 0 {
                    return s.detail_header(width, g, page, cx).into_any_element();
                }
                let Some(&i) = g.ids.get(n - 1) else {
                    return div().into_any_element();
                };
                div()
                    .px_6()
                    .child(s.track(i, n - 1, width, cx))
                    .into_any_element()
            }),
        )
        .size_full();
        col().size_full().child(rows)
    }
    fn detail_header(&self, width: f32, g: &Group, page: Page, cx: &mut Context<Self>) -> Div {
        let artist = matches!(page, Page::Artist(_));
        let first = g.ids[0];
        let songs = &self.player.songs;
        let playing = artist
            && self.player.view.latest().phase == Phase::Playing
            && self.player.current().is_some_and(|i| g.ids.contains(&i));
        let title = if artist {
            &songs[first].artist
        } else {
            &songs[first].album
        };
        let size: f32 = if artist { 168. } else { 232. };
        let cover = size.min((width * 0.32).max(92.));
        let heading = if artist {
            ((width + 88.) * 0.034).clamp(32., 48.)
        } else {
            ((width + 88.) * 0.05).clamp(40., 72.)
        };
        let meta = if artist {
            self.artist_meta(g, true)
        } else {
            format!(
                "{} · {} · {}",
                self.count_label(g.ids.len()),
                duration(g.seconds),
                self.chip(first)
            )
        };
        let action = if playing {
            Intent::Toggle
        } else {
            Intent::PlayGroup(page, false)
        };
        let buttons = row()
            .gap_3()
            .mt_3()
            .flex_wrap()
            .child(
                self.button("group-play", action, cx)
                    .h(px(44.))
                    .px_4()
                    .gap_2()
                    .font_weight(FontWeight::BOLD)
                    .bg(self.color(9))
                    .text_color(self.color(10))
                    .child(
                        svg()
                            .data(if playing { icons::PAUSE } else { icons::PLAY }.as_bytes())
                            .text_color(self.color(10))
                            .size(px(18.)),
                    )
                    .child(if playing {
                        self.tr("Pause", "一時停止")
                    } else {
                        self.tr("Play", "再生")
                    }),
            )
            .child(
                self.button("group-shuffle", Intent::PlayGroup(page, true), cx)
                    .h(px(44.))
                    .px_4()
                    .gap_2()
                    .border_1()
                    .border_color(self.color(6))
                    .child(
                        svg()
                            .data(icons::SHUFFLE.as_bytes())
                            .text_color(self.color(4))
                            .size(px(18.)),
                    )
                    .child(self.tr("Shuffle", "シャッフル")),
            );
        let mut info = col().flex_1().min_w_0().gap_2();
        info = if artist {
            info.child(
                self.button("back-artists", Intent::Go(Page::Artists), cx)
                    .justify_start()
                    .child(self.note(self.tr("Artists", "アーティスト"))),
            )
        } else {
            info.child(self.note(self.tr("Album", "アルバム")))
        };
        let info = info
            .child(self.heading(title.clone(), heading))
            .when(!artist, |i| {
                i.child(
                    div()
                        .text_size(px(18.))
                        .truncate()
                        .child(self.byline(first)),
                )
            })
            .child(self.note(meta).font_family("Geist Mono").text_size(px(12.)))
            .child(buttons);
        let mut header = col().w(px((width - 2.).max(1.))).gap_5().pb_4().child(
            row()
                .w_full()
                .items_end()
                .gap_6()
                .p_6()
                .when(!artist, |r| {
                    r.bg(linear_gradient(
                        180.,
                        linear_color_stop(
                            Rgba {
                                a: 0.38,
                                ..self.browse.tint
                            },
                            0.,
                        ),
                        linear_color_stop(
                            Rgba {
                                a: 0.,
                                ..self.browse.tint
                            },
                            1.,
                        ),
                    ))
                })
                .child(self.cover(g.cover, cover))
                .child(info),
        );
        if artist && g.albums > 1 {
            let mut shelf = row()
                .id("artist-albums")
                .gap_3()
                .overflow_x_scroll()
                .px_6()
                .h(px(208.));
            let mut start = 0;
            while start < g.ids.len() {
                let i = g.ids[start];
                let name = &songs[i].album;
                let end = start + g.ids[start..].partition_point(|&j| &songs[j].album == name);
                if !name.is_empty() {
                    shelf = shelf.child(
                        self.button(("artist-album", i), Intent::Go(Page::Album(i)), cx)
                            .flex_col()
                            .items_start()
                            .flex_none()
                            .w(px(152.))
                            .gap_1()
                            .rounded_lg()
                            .child(self.cover(i, 152.))
                            .child(div().truncate().w_full().child(name.clone()))
                            .child(self.note(self.count_label(end - start))),
                    );
                }
                start = end;
            }
            header = header
                .child(
                    div()
                        .px_6()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(18.))
                        .child(self.tr("Albums", "アルバム")),
                )
                .child(shelf);
        }
        header
    }
}

// RenderImage stores BGRA. Weight twelve hue buckets by chroma as in paletteFromPixels.
pub(super) fn vibrant(bytes: &[u8]) -> Option<Rgba> {
    let mut bins = [[0f64; 4]; 12];
    let mut total = [0f64; 4];
    for p in bytes.as_chunks::<4>().0.iter().filter(|p| p[3] >= 128) {
        let color = Rgba {
            r: p[2] as f32 / 255.,
            g: p[1] as f32 / 255.,
            b: p[0] as f32 / 255.,
            a: 1.,
        };
        let hsl = Hsla::from(color);
        let w = (hsl.s * (1. - (2. * hsl.l - 1.).abs())) as f64;
        let bin = &mut bins[((hsl.h * 12.) as usize).min(11)];
        for (n, channel) in [color.r, color.g, color.b, 1.].into_iter().enumerate() {
            total[n] += channel as f64;
            bin[n] += channel as f64 * w;
        }
    }
    if total[3] == 0. {
        return None;
    }
    let v = if bins.iter().map(|b| b[3]).sum::<f64>() / total[3] < 0.03 {
        total
    } else {
        bins.into_iter()
            .reduce(|a, b| if b[3] > a[3] { b } else { a })?
    };
    Some(Rgba {
        r: (v[0] / v[3]) as f32,
        g: (v[1] / v[3]) as f32,
        b: (v[2] / v[3]) as f32,
        a: 1.,
    })
}

impl Shell {
    pub(super) fn search_artists(&self, q: &str) -> Vec<usize> {
        let groups = &self.browse.artists;
        groups
            .order
            .iter()
            .map(|&n| groups.entries[n].ids[0])
            .filter(|&i| self.player.songs[i].artist.to_lowercase().contains(q))
            .take(6)
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::{Browse, Page, Song, duration, format_summary, letter};
    fn song(id: i64, name: &str, artist: &str, album: &str, ext: &str) -> Song {
        Song {
            id,
            title: name.into(),
            artist: artist.into(),
            album: album.into(),
            duration: 120.,
            audio: echovault_storage::library::AudioFacts {
                extension: ext.into(),
                depth: 16,
                rate: 44100,
                ..Default::default()
            },
        }
    }
    #[test]
    fn palette_ignores_transparent_samples() {
        assert!(super::vibrant(&[255, 0, 0, 0]).is_none());
        assert_eq!(
            super::vibrant(&[255, 0, 0, 0, 0, 0, 255, 255]),
            Some(gpui::rgb(0xff0000))
        );
        assert_eq!(
            super::vibrant(&[0, 0, 0, 255, 255, 255, 255, 255])
                .unwrap()
                .r,
            0.5
        );
    }
    #[test]
    fn compilation_and_artist_order() {
        let songs = vec![
            song(1, "Third", "J. A.", "Volume 10", "flac"),
            song(2, "Alpha", "B", "Volume 10", "mp3"),
            song(3, "Blue", "j a", "Volume 2", "flac"),
            song(4, "Zero", "B", "", "wav"),
        ];
        let mut index = Browse::build(&songs, 0, 0);
        assert_eq!(index.albums.order.len(), 2);
        let album = index.group(&songs, Page::Album(1)).unwrap();
        assert_eq!(album.ids, [1, 0]);
        assert_eq!(format_summary(&songs, &album.ids, "Mixed"), "Mixed");
        assert_eq!(index.tracks(&songs, Page::Artist(0)), Some(&[0, 2][..]));
        assert_eq!(index.tracks(&songs, Page::Artist(1)), Some(&[3, 1][..]));
        for sort in [0, 1] {
            index.albums.arrange(&songs, false, sort);
            assert_eq!(index.albums.entries[index.albums.order[0]].ids, [2]);
        }
        index.albums.arrange(&songs, false, 2);
        assert_eq!(index.albums.entries[index.albums.order[0]].ids, [1, 0]);
        assert_eq!(letter("  Écho"), 'E');
        assert_eq!(letter("夜"), '#');
        assert_eq!(duration(3601.), "1 h 0 min");
    }
}
