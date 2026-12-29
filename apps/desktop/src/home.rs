use super::*;
use echovault_core::Queue;
use echovault_storage::library::Song;
use std::{collections::HashSet, time::Instant};

struct Restore {
    previous: Arc<Queue>,
    source: Option<usize>,
    until: Instant,
}

#[derive(Default)]
pub(super) struct HomeData {
    pub shelves: [Vec<usize>; 3],
    handles: [ScrollHandle; 4],
    source: Option<usize>,
    restore: Option<Restore>,
    name: String,
    pub lists: Vec<(i64, String, usize)>,
    failed: bool,
    artists: usize,
    albums: usize,
    known: usize,
    lossless: usize,
    enhanceable: usize,
    hours: f64,
    gb: f64,
}

pub(super) struct Format {
    pub codec: &'static str,
    pub tier: &'static str,
    pub detail: String,
}

fn decimal(n: f64) -> String {
    format!("{:.1}", n).trim_end_matches(".0").to_owned()
}
fn grouped(n: usize) -> String {
    let s = n.to_string();
    let mut result = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            result.push(',')
        }
        result.push(c);
    }
    result
}

pub(super) fn describe(s: &Song) -> Option<Format> {
    let a = &s.audio;
    let (codec, lossy) = match a.extension.as_str() {
        "flac" => ("FLAC", false),
        "wav" => ("WAV", false),
        "aiff" | "aif" => ("AIFF", false),
        "alac" => ("ALAC", false),
        "opus" => ("Opus", true),
        "mp3" => ("MP3", true),
        "ogg" => ("OGG", true),
        "aac" => ("AAC", true),
        "dsf" | "dff" => {
            return Some(Format {
                codec: if a.extension == "dsf" { "DSF" } else { "DFF" },
                tier: "DSD",
                detail: if a.rate == 0 {
                    String::new()
                } else {
                    let base = if a.rate.is_multiple_of(48000) {
                        48000.
                    } else {
                        44100.
                    };
                    format!(
                        "DSD{} / {} MHz",
                        (a.rate as f64 / base).round(),
                        decimal(a.rate as f64 / 1e6)
                    )
                },
            });
        }
        _ => return None,
    };
    let tier = if lossy {
        "Lossy"
    } else if a.depth >= 24 || a.rate > 48000 {
        "Hi-Res"
    } else {
        "Lossless"
    };
    let detail = if !lossy && a.depth > 0 && a.rate > 0 {
        format!("{}-bit / {} kHz", a.depth, decimal(a.rate as f64 / 1000.))
    } else if a.bitrate > 0 {
        format!("{} kbps", (a.bitrate as f64 / 1000.).round())
    } else if a.size > 0 && s.duration > 0. {
        format!("{} kbps", (a.size as f64 * 0.008 / s.duration).round())
    } else {
        String::new()
    };
    Some(Format {
        codec,
        tier,
        detail,
    })
}

impl HomeData {
    pub fn load(player: &Runtime) -> Self {
        let mut data = Self::default();
        data.reload(player);
        data
    }
    pub fn reload(&mut self, player: &Runtime) {
        let songs = &player.songs;
        let mut data = Self {
            source: self.source,
            restore: self.restore.take(),
            ..Self::default()
        };
        let mut artists = HashSet::new();
        let mut albums = HashSet::new();
        for song in songs {
            if !song.artist.is_empty() {
                artists.insert(&song.artist);
            }
            if !song.album.is_empty() {
                albums.insert(&song.album);
            }
            if let Some(format) = describe(song) {
                data.known += 1;
                if format.tier != "Lossy" {
                    data.lossless += 1;
                } else if !song.audio.enhanced {
                    data.enhanceable += 1;
                }
            }
            data.hours += song.duration / 3600.;
            data.gb += song.audio.size as f64 / 1e9;
        }
        data.artists = artists.len();
        data.albums = albums.len();
        match player.db.home_shelves() {
            Ok(shelves) => {
                data.shelves = shelves.map(|ids| {
                    ids.into_iter()
                        .filter_map(|id| songs.binary_search_by_key(&id, |s| s.id).ok())
                        .collect()
                })
            }
            Err(_) => data.failed = true,
        }
        match player.db.profile() {
            Ok((name, _)) => data.name = name,
            Err(_) => data.failed = true,
        }
        match player.db.playlists() {
            Ok(lists) => {
                for list in lists {
                    match player
                        .db
                        .members(list.id, &echovault_domain::Account::SignedOut)
                    {
                        Ok(items) => data.lists.push((list.id, list.name, items.len())),
                        Err(_) => data.failed = true,
                    }
                }
            }
            Err(_) => data.failed = true,
        }
        *self = data;
    }
    pub fn featured(&self) -> Option<(usize, usize)> {
        self.shelves
            .iter()
            .enumerate()
            .find_map(|(n, v)| v.first().map(|i| (n, *i)))
    }
    pub fn forget_queue(&mut self) {
        self.source = None;
        self.restore = None;
    }
    pub fn expire(&mut self) -> bool {
        if self
            .restore
            .as_ref()
            .is_some_and(|u| u.until <= Instant::now())
        {
            self.restore = None;
            true
        } else {
            false
        }
    }
    pub fn scroll(&self, id: usize, dir: i8) {
        let h = &self.handles[id];
        let x = h.offset().x - h.bounds().size.width * 0.85 * dir as f32;
        h.set_offset(point(x.clamp(-h.max_offset().x, px(0.)), px(0.)));
    }
}
impl Shell {
    pub(super) fn queue_from(&mut self, ids: Vec<usize>, at: usize, source: Option<usize>) {
        let Some(&index) = ids.get(at) else {
            return;
        };
        let q = self.player.view.latest().queue.clone();
        if source.is_some()
            && self.home_data.source == source
            && let Some(e) = q
                .entries()
                .iter()
                .find(|e| matches!(e.source,echovault_domain::SourceId::Local{content} if content==self.player.songs[index].id as u64))
        {
            self.player.send(Command::Select(e.occurrence));
            return;
        }
        let entries = ids.into_iter().map(|i| self.player.entry(i)).collect();
        if let Some(next) = Queue::collection(entries, at, q.repeat()) {
            self.player.send(Command::PlayQueue(Arc::new(next)));
            if self.player.error.is_none() {
                self.home_data.restore = if source.is_some() && q.selected().is_some() {
                    Some(Restore {
                        previous: q,
                        source: self.home_data.source,
                        until: Instant::now() + Duration::from_secs(5),
                    })
                } else {
                    None
                };
                self.home_data.source = source;
            }
        }
    }
    pub(super) fn undo_queue(&mut self) {
        if !self.home_data.expire()
            && let Some(undo) = self.home_data.restore.take()
        {
            self.player.send(Command::PlayQueue(undo.previous.clone()));
            if self.player.error.is_none() {
                self.home_data.source = undo.source;
            } else {
                self.home_data.restore = Some(undo);
            }
        }
    }
    pub(super) fn toast(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.home_data.restore.as_ref()?;
        Some(
            row()
                .absolute()
                .bottom_4()
                .left_4()
                .gap_4()
                .px_4()
                .py_2()
                .bg(self.color(2))
                .border_1()
                .border_color(self.color(6))
                .rounded_lg()
                .shadow_lg()
                .child(self.tr("Queue replaced", "再生キューを置き換えました"))
                .child(
                    self.button("undo-queue", Intent::UndoQueue, cx)
                        .font_weight(FontWeight::SEMIBOLD)
                        .px_2()
                        .py_1()
                        .child(self.tr("Undo", "元に戻す")),
                ),
        )
    }
    fn caption(&self, text: impl Into<SharedString>) -> Div {
        self.note(text).text_size(px(12.)).line_height(px(18.))
    }
    fn shelf_title(&self, id: usize) -> &'static str {
        match id {
            0 => self.tr("Jump back in", "続きから再生"),
            1 => self.tr("Recently added", "最近追加した曲"),
            2 => self.tr("Most Played", "よく再生される曲"),
            _ => self.tr("Your Playlists", "あなたのプレイリスト"),
        }
    }
    pub(super) fn count_label(&self, count: usize) -> String {
        format!(
            "{} {}",
            count,
            if self.ja {
                "曲"
            } else if count == 1 {
                "track"
            } else {
                "tracks"
            }
        )
    }
    fn shelf(&self, id: usize, width: f32, cx: &mut Context<Self>) -> Option<Div> {
        let data = &self.home_data;
        let playlists = id == 3;
        let skip = usize::from(data.featured().is_some_and(|(n, _)| n == id));
        let count = if playlists {
            1 + data.lists.len().min(12)
        } else {
            data.shelves[id].len() - skip
        };
        if count == 0 {
            return None;
        }
        let h = &data.handles[id];
        let mut head = row().px_3().gap_2().child(
            div()
                .flex_1()
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.shelf_title(id)),
        );
        if !playlists {
            head = head.child(
                self.button(("play-shelf", id), Intent::Shelf(id, 0), cx)
                    .px_2()
                    .py_1()
                    .child(
                        self.caption(self.tr("▶  Play", "▶  再生"))
                            .font_weight(FontWeight::SEMIBOLD),
                    ),
            );
        }
        head = head.child(
            self.button(
                ("all-shelf", id),
                Intent::Go(if playlists {
                    Page::Playlists
                } else {
                    Page::Songs
                }),
                cx,
            )
            .px_2()
            .py_1()
            .child(
                self.caption(self.tr("See all", "すべて表示"))
                    .font_weight(FontWeight::SEMIBOLD),
            ),
        );
        let card_width = ((width + 4.) / count as f32 - 4.).clamp(168., 190.);
        if (card_width + 4.) * count as f32 > width + 5. {
            for (dir, label, enabled) in [
                (-1, "‹", h.offset().x < px(-1.)),
                (
                    1,
                    "›",
                    h.max_offset().x <= px(0.) || h.offset().x + h.max_offset().x > px(1.),
                ),
            ] {
                let arrow = row()
                    .justify_center()
                    .size(px(28.))
                    .border_1()
                    .border_color(self.color(6))
                    .rounded_full()
                    .text_size(px(18.))
                    .child(label);
                head = if enabled {
                    head.child(
                        arrow
                            .id(("shelf-arrow", id * 2 + usize::from(dir > 0)))
                            .cursor_pointer()
                            .hover(|b| b.bg(self.color(2)))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.act(Intent::ScrollShelf(id, dir), w);
                                cx.notify();
                            })),
                    )
                } else {
                    head.child(arrow.opacity(0.35))
                };
            }
        }
        let mut cards = row()
            .id(("shelf-row", id))
            .items_start()
            .w_full()
            .gap_1()
            .overflow_x_scroll()
            .track_scroll(h)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()));
        let slots = (skip..count + skip).map(|n| {
            (
                n,
                data.shelves.get(id).and_then(|items| items.get(n)).copied(),
            )
        });
        for (n, song) in slots {
            let side = card_width - 24.;
            let (action, title, subtitle, art, tag) = if playlists {
                let (action, title, subtitle) = self.playlist_link(n);
                (
                    action,
                    title,
                    subtitle,
                    self.list_art(n, side).into_any_element(),
                    None,
                )
            } else {
                let i = song?;
                let s = &self.player.songs[i];
                (
                    Intent::Shelf(id, n),
                    s.title.clone(),
                    self.byline(i),
                    self.cover(i, side).into_any_element(),
                    describe(s),
                )
            };
            let mut tile = self
                .button(("shelf-card", id * 16 + n), action, cx)
                .flex_col()
                .flex_none()
                .justify_start()
                .items_start()
                .p_3()
                .w(px(card_width))
                .gap_1()
                .rounded(px(16.))
                .child(art)
                .child(
                    div()
                        .mt_1()
                        .w_full()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(self.caption(subtitle).w_full());
            if let Some(fmt) = tag {
                let text = if fmt.detail.is_empty() {
                    fmt.codec.into()
                } else {
                    format!("{} · {}", fmt.codec, fmt.detail)
                };
                tile = tile.child(self.caption(text).font_family("Geist Mono").w_full());
            }
            cards = cards.child(tile);
        }
        Some(col().flex_none().gap_1().child(head).child(cards))
    }
    pub(super) fn chip(&self, i: usize) -> String {
        let s = &self.player.songs[i];
        let Some(f) = describe(s) else {
            return self.tr("Source", "ソース").into();
        };
        if f.tier != "Lossy" && s.audio.depth > 0 && s.audio.rate > 0 {
            format!(
                "{} {}/{}",
                f.codec,
                s.audio.depth,
                decimal(s.audio.rate as f64 / 1000.)
            )
        } else if let Some(k) = f.detail.strip_suffix(" kbps") {
            format!("{} {}k", f.codec, k)
        } else {
            f.codec.into()
        }
    }
    pub(super) fn byline(&self, i: usize) -> String {
        let artist = &self.player.songs[i].artist;
        if artist.is_empty() {
            self.tr("Unknown Artist", "不明なアーティスト").into()
        } else {
            artist.clone()
        }
    }
    fn list_art(&self, n: usize, side: f32) -> Div {
        row()
            .justify_center()
            .size(px(side))
            .rounded(px(10.))
            .bg(self.color(7))
            .text_size(px(40.))
            .child(if n == 0 { "♥" } else { "♫" })
    }
    pub(super) fn playlist_link(&self, n: usize) -> (Intent, String, String) {
        if n == 0 {
            return (
                Intent::Go(Page::Liked),
                self.tr("Liked Songs", "いいねした曲").into(),
                self.count_label(self.likes.len()),
            );
        }
        let (id, name, count) = &self.home_data.lists[n - 1];
        (
            Intent::Go(Page::Playlist(*id)),
            name.clone(),
            self.count_label(*count),
        )
    }
    pub(super) fn playlists_page(&self, cx: &mut Context<Self>) -> Div {
        let mut page = col()
            .gap_3()
            .child(self.heading(self.tr("Playlists", "プレイリスト"), 38.));
        for n in 0..=self.home_data.lists.len() {
            let (action, name, count) = self.playlist_link(n);
            page = page.child(
                self.button(("playlist-link", n), action, cx)
                    .rounded_lg()
                    .justify_start()
                    .gap_3()
                    .child(self.list_art(n, 56.))
                    .child(name)
                    .child(self.caption(count)),
            );
        }
        page
    }

    pub(super) fn home(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let data = &self.home_data;
        let hour = if self.player.fixture {
            9
        } else {
            jiff::Zoned::now().hour()
        };
        let mut greeting = match hour {
            5..12 => self.tr("Good morning", "おはようございます"),
            12..17 => self.tr("Good afternoon", "こんにちは"),
            _ => self.tr("Good evening", "こんばんは"),
        }
        .to_string();
        if !data.name.is_empty() {
            greeting.push_str(", ");
            greeting.push_str(&data.name);
        }
        let count = self.player.songs.len();
        let size = ((width + 88.) * 0.034).clamp(32., 48.);
        let mut heading = col()
            .pt_3()
            .gap_1()
            .child(self.heading(greeting, size).line_height(px(size * 1.05)));
        if count > 0 {
            let stats = format!(
                "{} {} · {} {} · {} {}",
                grouped(count),
                self.tr("tracks", "曲"),
                grouped(data.artists),
                self.tr("artists", "アーティスト"),
                grouped(data.albums),
                self.tr("albums", "アルバム")
            );
            heading = heading.child(
                self.caption(stats)
                    .font_family("Geist Mono")
                    .text_color(self.color(8)),
            );
        }
        let mut page = col().gap_6().child(heading);
        if data.failed {
            page = page.child(
                row()
                    .justify_between()
                    .child(self.note(self.tr(
                        "Couldn't load part of your library.",
                        "ライブラリの一部を読み込めませんでした。",
                    )))
                    .child(
                        self.button("retry", Intent::RefreshHome, cx)
                            .p_2()
                            .child(self.tr("Retry", "再試行")),
                    ),
            );
        }
        if count == 0 {
            return page.child(
                col()
                    .items_center()
                    .gap_3()
                    .py_12()
                    .child(div().text_size(px(40.)).child("♫"))
                    .child(
                        self.heading(self.tr("Your library is empty", "ライブラリが空です"), 28.),
                    )
                    .child(self.note(self.tr(
                        "Add a folder to start building your collection.",
                        "フォルダを追加してコレクションを作りましょう。",
                    )))
                    .child(
                        self.button("folder", Intent::Go(Page::Media), cx)
                            .bg(self.color(9))
                            .text_color(self.color(10))
                            .px_4()
                            .h(px(44.))
                            .child(self.tr("Add Folder", "フォルダを追加")),
                    ),
            );
        }
        let mut facts = row().items_start().flex_wrap().gap_y_3();
        let sub = if self.ja {
            format!("{} 曲中 {} 曲", data.known, data.lossless)
        } else {
            format!("{} of {} tracks", data.lossless, data.known)
        };
        let pct = (data.lossless as f64 * 100. / data.known.max(1) as f64).round();
        for (n, (label, value, hint)) in [
            (self.tr("Lossless", "ロスレス"), format!("{pct}%"), sub),
            (
                self.tr("Listening time", "再生時間の合計"),
                format!("{} {}", decimal(data.hours), self.tr("h", "時間")),
                String::new(),
            ),
            (
                self.tr("Library size", "ライブラリのサイズ"),
                format!("{} GB", decimal(data.gb)),
                String::new(),
            ),
            (
                self.tr("Lossy, not enhanced", "非可逆・未エンハンス"),
                data.enhanceable.to_string(),
                self.tr("Open Enhance Studio", "エンハンススタジオを開く")
                    .into(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if n == 3 && data.enhanceable == 0 {
                continue;
            }
            let fact = col()
                .gap(px(2.))
                .pr_6()
                .when(n != 0, |f| {
                    f.pl_6().border_l_1().border_color(self.color(6))
                })
                .child(self.caption(label))
                .child(
                    div()
                        .font_family("Geist Mono")
                        .text_size(px(22.))
                        .line_height(px(30.))
                        .child(value),
                )
                .when(!hint.is_empty(), |f| f.child(self.caption(hint)));
            facts = if n == 3 {
                facts.child(
                    self.button("enhance-facts", Intent::Go(Page::Enhance), cx)
                        .rounded_md()
                        .child(fact),
                )
            } else {
                facts.child(fact)
            };
        }
        page = page.child(facts);
        if let Some((id, i)) = data.featured() {
            let playing = self.player.current() == Some(i)
                && self.player.view.latest().phase == Phase::Playing;
            let s = &self.player.songs[i];
            let label = if playing {
                self.tr("Now Playing", "再生中")
            } else if id == 0 {
                self.tr("Continue listening", "続きを聴く")
            } else {
                self.shelf_title(id)
            };
            let mut actions = row().flex_wrap().mt_3().gap_3().child(
                self.button("featured", Intent::Featured, cx)
                    .px_4()
                    .h(px(44.))
                    .gap_2()
                    .bg(self.color(9))
                    .text_color(self.color(10))
                    .font_weight(FontWeight::BOLD)
                    .child(if playing { "Ⅱ" } else { "▶" })
                    .child(if playing {
                        self.tr("Pause", "一時停止")
                    } else {
                        self.tr("Play", "再生")
                    }),
            );
            if let Some(format) = describe(s) {
                actions = actions.child(
                    row()
                        .gap_2()
                        .px_2()
                        .py(px(2.))
                        .border_1()
                        .border_color(self.color(6))
                        .rounded(px(6.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format.tier.to_uppercase()),
                        )
                        .child(self.caption(format.detail).font_family("Geist Mono")),
                );
            }
            page = page.child(
                row()
                    .gap_6()
                    .p_4()
                    .bg(self.color(2))
                    .rounded(px(22.))
                    .border_1()
                    .border_color(self.color(6))
                    .child(self.cover(i, 136.))
                    .child(
                        col()
                            .gap_1()
                            .min_w_0()
                            .flex_1()
                            .child(self.heading(s.title.clone(), size))
                            .child(self.note(self.byline(i)).text_size(px(16.)))
                            .child(actions.child(self.caption(label))),
                    ),
            );
        }
        let mut body = col().mx(px(-12.)).gap_8();
        for id in 0..4 {
            if let Some(shelf) = self.shelf(id, width - 26., cx) {
                body = body.child(shelf);
            }
        }
        page.child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::{HomeData, Song, describe, grouped};
    #[test]
    fn banner_precedence_and_source_formats() {
        let mut data = HomeData::default();
        assert_eq!(data.featured(), None);
        data.shelves[1] = vec![8, 7];
        data.shelves[2] = vec![5];
        assert_eq!(data.featured(), Some((1, 8)));
        data.shelves[0] = vec![2];
        assert_eq!(data.featured(), Some((0, 2)));
        let mut s = Song {
            id: 1,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            duration: 10.,
            audio: Default::default(),
        };
        s.audio.extension = "m4a".into();
        assert!(describe(&s).is_none());
        s.audio.extension = "flac".into();
        s.audio.depth = 24;
        s.audio.rate = 88200;
        let fmt = describe(&s).unwrap();
        assert_eq!(
            (fmt.tier, fmt.detail.as_str()),
            ("Hi-Res", "24-bit / 88.2 kHz")
        );
        s.audio.extension = "mp3".into();
        s.audio.size = 400000;
        assert_eq!(describe(&s).unwrap().detail, "320 kbps");
        assert_eq!(grouped(1234567), "1,234,567");
    }
}
