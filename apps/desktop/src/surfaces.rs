use super::*;
use jiff::Zoned;
impl Shell {
    pub(super) fn filtered(&self) -> Vec<usize> {
        if let Page::Playlist(id) = self.page {
            return self
                .player
                .db
                .members(id, &echovault_domain::Account::SignedOut)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(_, s)| match s {
                    echovault_domain::SourceId::Local { content } => self
                        .player
                        .songs
                        .iter()
                        .position(|s| s.id as u64 == content),
                    _ => None,
                })
                .collect();
        }
        if self.page == Page::Search {
            return self
                .matches
                .iter()
                .take(if self.expanded { usize::MAX } else { 8 })
                .copied()
                .collect();
        }
        self.player
            .songs
            .iter()
            .enumerate()
            .filter(|(i, s)| match self.page {
                Page::Liked => self.likes.contains(i),

                Page::Artist(n) => s.artist == self.player.songs[n].artist,
                Page::Album(n) => s.album == self.player.songs[n].album,
                _ => true,
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn home(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let hour = if self.player.fixture {
            9
        } else {
            Zoned::now().hour()
        };
        let greeting = match hour {
            5..12 => self.tr("Good morning", "おはようございます"),
            12..17 => self.tr("Good afternoon", "こんにちは"),
            _ => self.tr("Good evening", "こんばんは"),
        };
        let tracks = &self.player.songs;
        let mut page = col()
            .gap_5()
            .child(self.heading(greeting, (width * 0.05).clamp(38., 68.)));
        if tracks.is_empty() {
            return page
                .child(self.note(self.tr("Your library is empty", "ライブラリは空です")))
                .child(
                    self.button("folder", Intent::Go(Page::Media), cx)
                        .bg(self.color(4))
                        .text_color(self.color(0))
                        .w(px(144.))
                        .h(px(44.))
                        .child(self.tr("Add folder", "フォルダを追加")),
                );
        }
        let artists = tracks
            .iter()
            .map(|s| &s.artist)
            .collect::<std::collections::HashSet<_>>()
            .len();
        let albums = tracks
            .iter()
            .map(|s| &s.album)
            .collect::<std::collections::HashSet<_>>()
            .len();
        let hours = tracks.iter().map(|s| s.duration).sum::<f64>() / 3600.;
        page = page.child(self.note(format!(
            "{} {}  ·  {artists} {}  ·  {albums} {}",
            tracks.len(),
            self.tr("tracks", "曲"),
            self.tr("Artists", "アーティスト"),
            self.tr("Albums", "アルバム")
        )));
        let mut facts = row().gap_4().py_3();
        for (label, value) in [
            (
                self.tr("Lossless", "ロスレス"),
                if self.player.fixture { "100%" } else { "—" }.to_owned(),
            ),
            (
                self.tr("Listening time", "再生時間"),
                format!("{hours:.2} h"),
            ),
            (
                self.tr("Library size", "ライブラリサイズ"),
                if self.player.fixture {
                    "0.03 GB"
                } else {
                    "—"
                }
                .into(),
            ),
        ] {
            facts = facts.child(
                col()
                    .flex_1()
                    .px_3()
                    .border_l_1()
                    .border_color(self.color(3))
                    .child(self.note(label))
                    .child(
                        div()
                            .font_family("Consolas")
                            .text_size(px(23.))
                            .child(value),
                    ),
            );
        }
        let i = self.player.current().unwrap_or(0);
        let s = &tracks[i];
        let playing = self.player.view.latest().phase == Phase::Playing;
        let featured = row()
            .gap_5()
            .bg(self.color(2))
            .border_1()
            .border_color(self.color(3))
            .rounded(px(22.))
            .p_4()
            .child(self.cover(i, 136.))
            .child(
                col()
                    .gap_2()
                    .flex_1()
                    .min_w_0()
                    .child(self.heading(s.title.clone(), 36.))
                    .child(self.note(s.artist.clone()))
                    .child(
                        row()
                            .gap_3()
                            .child(
                                self.button("play", Intent::Toggle, cx)
                                    .px_5()
                                    .h(px(44.))
                                    .bg(self.color(4))
                                    .text_color(self.color(0))
                                    .child(if playing {
                                        self.tr("Ⅱ   Pause", "Ⅱ   一時停止")
                                    } else {
                                        self.tr("▶   Play", "▶   再生")
                                    }),
                            )
                            .when(self.player.fixture, |r| {
                                r.child(self.note("WAV  ·  16-bit / 48 kHz"))
                            }),
                    ),
            );
        let mut shelf = row().gap_4();
        let n = (((width - 48.) / 155.).floor() as usize).clamp(1, 8);
        let side = ((width - 74.) / n as f32 - 14.).max(70.);
        for (id, song) in tracks.iter().enumerate().take(n) {
            shelf = shelf.child(
                self.button(("shelf", id), Intent::Play(id), cx)
                    .flex_col()
                    .items_start()
                    .rounded_lg()
                    .gap_1()
                    .w(px(side))
                    .child(self.cover(id, side))
                    .child(div().truncate().child(song.title.clone()))
                    .child(self.note(song.artist.clone())),
            );
        }
        page.child(facts)
            .child(featured)
            .child(
                row()
                    .gap_4()
                    .child(self.note(self.tr("jump back in", "もう一度聴く")))
                    .child(div().flex_1().h(px(1.)).bg(self.color(3)))
                    .child(
                        self.button("more", Intent::Go(Page::Songs), cx)
                            .child(self.tr("See all", "すべて表示")),
                    ),
            )
            .child(shelf)
    }

    fn track(&self, i: usize, width: f32, cx: &mut Context<Self>) -> Div {
        let s = &self.player.songs[i];
        row()
            .w(px((width - 50.).max(120.)))
            .h(px(62.))
            .gap_3()
            .border_b_1()
            .border_color(self.color(3))
            .child(
                self.button(("track", i), Intent::Play(i), cx)
                    .justify_start()
                    .rounded_md()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    .child(self.cover(i, 40.))
                    .child(div().truncate().child(s.title.clone())),
            )
            .when(width > 550., |r| {
                r.child(
                    self.button(("artist", i), Intent::Go(Page::Artist(i)), cx)
                        .w(relative(0.22))
                        .justify_start()
                        .child(self.note(s.artist.clone())),
                )
            })
            .when(width > 760., |r| {
                r.child(
                    self.button(("album", i), Intent::Go(Page::Album(i)), cx)
                        .w(relative(0.22))
                        .justify_start()
                        .child(self.note(s.album.clone())),
                )
            })
            .child(self.note(clock(s.duration as u64)))
            .child(
                self.button(("more", i), Intent::Menu(i), cx)
                    .size(px(32.))
                    .child("•••"),
            )
    }
    fn collection(&self, width: f32, cx: &mut Context<Self>) -> Div {
        use Page::*;
        let songs = &self.player.songs;
        let title = match self.page {
            Playlist(id) => self
                .player
                .db
                .playlists()
                .unwrap_or_default()
                .into_iter()
                .find(|p| p.id == id)
                .map(|p| p.name)
                .unwrap_or_default(),
            Library => self.tr("Library", "ライブラリ").into(),
            Artists => self.tr("Artists", "アーティスト").into(),
            Artist(i) => songs[i].artist.clone(),
            Album(i) => songs[i].album.clone(),
            Search => format!("“{}”", self.query),
            Liked => self.tr("Liked Songs", "お気に入り").into(),
            _ => self.tr("All Songs", "すべての曲").into(),
        };
        let mut ids = self.filtered();
        let grid = matches!(self.page, Library | Artists);
        let artist = self.page == Artists;
        if grid {
            let mut seen = std::collections::HashSet::new();
            ids.retain(|&i| seen.insert((&songs[i].artist, (!artist).then_some(&songs[i].album))));
        }
        let count = ids.len();
        let columns = if grid {
            (((width - 44.) / 164.) as usize).max(1)
        } else {
            1
        };
        let side = ((width - 48.) / columns as f32 - 16.).max(50.);
        let mut body = col().p_6().size_full().gap_4().child(
            row()
                .gap_3()
                .child(self.heading(title, 46.))
                .child(self.note(count.to_string())),
        );
        if self.page == Search && self.searching {
            return body.child(self.note(self.tr("Searching…", "検索中…")));
        }
        if self.page == Search && !self.expanded && self.matches.len() > 8 {
            body = body.child(
                row()
                    .id("expand-search")
                    .cursor_pointer()
                    .justify_end()
                    .child(self.tr("See all songs", "すべての曲を表示"))
                    .on_click(cx.listener(|s, _, _, cx| s.request_search(true, cx))),
            );
        }
        if ids.is_empty() {
            return body.child(self.note(self.tr("No results", "結果がありません")));
        }
        if self.page == Search {
            body = body.child(self.note(self.tr(
                "Songs   ·   Apple Music unavailable",
                "曲   ·   Apple Music を利用できません",
            )));
        }
        let list = uniform_list(
            "collection",
            count.div_ceil(columns),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|n| {
                        if !grid {
                            return this.track(ids[n], width, cx);
                        }
                        let mut line = row().gap_4().pb_5();
                        for &i in &ids[n * columns..((n + 1) * columns).min(count)] {
                            let s = &this.player.songs[i];
                            let next = if artist { Artist(i) } else { Album(i) };
                            let label = if artist { &s.artist } else { &s.album };
                            line = line.child(
                                this.button(("tile", i), Intent::Go(next), cx)
                                    .w(px(side))
                                    .flex_col()
                                    .items_start()
                                    .rounded_lg()
                                    .gap_1()
                                    .child(
                                        div()
                                            .overflow_hidden()
                                            .when(artist, |d| d.rounded_full())
                                            .child(this.cover(i, side)),
                                    )
                                    .child(div().truncate().child(label.clone()))
                                    .when(!artist, |d| d.child(this.note(s.artist.clone()))),
                            );
                        }
                        line
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0();
        body.child(list.w_full())
    }
    fn media(&self, cx: &mut Context<Self>) -> Div {
        let mut body = col()
            .gap_5()
            .child(self.heading(self.tr("Media Management", "メディア管理"), 42.));
        if self.scanning {
            return body.child(self.note(self.tr("Scanning…", "スキャン中…")));
        }
        body = body.child(
            row()
                .id("add")
                .cursor_pointer()
                .rounded_full()
                .px_4()
                .h(px(44.))
                .bg(self.color(4))
                .text_color(self.color(0))
                .child(self.tr("+ Add folder", "＋ フォルダを追加"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.scanning {
                        return;
                    }
                    let importer = this.player.importer();
                    let prompt = cx.prompt_for_paths(PathPromptOptions {
                        files: false,
                        directories: true,
                        multiple: false,
                        prompt: None,
                    });
                    cx.spawn(async move |this, cx| {
                        let Ok(Ok(Some(mut paths))) = prompt.await else {
                            return;
                        };
                        let Some(root) = paths.pop() else { return };
                        if this
                            .update(cx, |s, cx| {
                                s.scanning = true;
                                cx.notify()
                            })
                            .is_err()
                        {
                            return;
                        }
                        let result = cx
                            .background_executor()
                            .spawn(async move { importer(root) })
                            .await;
                        let _ = this.update(cx, |s, cx| {
                            s.scanning = false;
                            match result {
                                Ok(songs) => {
                                    s.player.songs = songs;
                                    s.player.error = None;
                                    s.menu = None;
                                    s.back.clear();
                                    s.forward.clear();
                                    s.likes = s.player.liked();
                                    s.page = Page::Library;
                                    s.request_search(false, cx);
                                }
                                Err(_) => s.player.error = Some("Scan failed".into()),
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                })),
        );
        if let Some(error) = &self.player.error {
            body = body.child(self.note(error.clone()));
        }
        body
    }
    pub(super) fn content(&self, width: f32, cx: &mut Context<Self>) -> Div {
        use Page::*;
        let page = match self.page {
            Home => self.home(width, cx),
            Library | Songs | Artists | Artist(_) | Album(_) | Search | Liked | Playlist(_) => {
                return self.collection(width, cx);
            }
            Apple => col()
                .gap_4()
                .child(self.heading("Apple Music", 48.))
                .child(self.note(self.tr(
                    "Apple Music playback is unavailable on this device.",
                    "このデバイスでは Apple Music を再生できません。",
                ))),
            Media => self.media(cx),
            Enhance => col()
                .child(self.heading("Enhance", 42.))
                .child(self.note(self.tr("Unavailable", "利用できません"))),
            Profile | Settings => {
                let mut body = col()
                    .gap_5()
                    .child(self.heading(self.tr("Settings", "設定"), 46.));
                let nav = col()
                    .gap_2()
                    .w(px(184.))
                    .child(
                        self.button("settings-profile", Intent::Go(Profile), cx)
                            .h(px(40.))
                            .child(self.tr("Profile", "プロフィール")),
                    )
                    .child(
                        self.button("appearance", Intent::Go(Settings), cx)
                            .h(px(40.))
                            .child(self.tr("Appearance", "外観")),
                    )
                    .child(
                        self.button("locale", Intent::Locale, cx)
                            .h(px(40.))
                            .child(self.tr("Language & Region", "言語と地域")),
                    );
                let pane = if self.page == Profile {
                    col()
                        .gap_3()
                        .child(self.heading(self.tr("Profile", "プロフィール"), 32.))
                        .child(self.note(if self.player.fixture {
                            "Fixture"
                        } else {
                            "EchoVault"
                        }))
                } else {
                    col()
                        .gap_4()
                        .child(self.heading(self.tr("Appearance", "外観"), 32.))
                        .child(self.button("motion", Intent::Motion, cx).h(px(40.)).child(
                            if self.layout.reduced_motion {
                                self.tr("Reduced motion", "視差効果を減らす")
                            } else {
                                self.tr("Motion", "モーション")
                            },
                        ))
                        .child(
                            self.card()
                                .p_4()
                                .gap_3()
                                .child(self.tr("Theme", "テーマ"))
                                .child(
                                    self.button("swap", Intent::Theme, cx)
                                        .h(px(44.))
                                        .bg(self.color(2))
                                        .child(if self.light { "Obsidian" } else { "Paper" }),
                                ),
                        )
                };
                body = body.child(row().items_start().gap_5().child(nav).child(pane.flex_1()));
                body
            }
            Immersive => col(),
        };
        col().size_full().child(
            col()
                .id("body")
                .size_full()
                .overflow_y_scroll()
                .p_6()
                .child(page.flex_none()),
        )
    }
    pub(super) fn lyric_lines(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let Some(lines) = self
            .player
            .lyrics
            .get(&self.player.songs[i].id)
            .filter(|l| !l.is_empty())
        else {
            return self.note(self.tr("No lyrics available", "歌詞がありません"));
        };
        let now = self.player.view.latest().position.elapsed.as_millis() as u64;
        let current = lines.partition_point(|(ms, _)| *ms <= now);
        let mut body = col().gap_2().flex_1().min_w_0();
        for (n, (ms, text)) in lines
            .iter()
            .enumerate()
            .skip(current.saturating_sub(3))
            .take(6)
        {
            body = body.child(
                self.button(("line", n), Intent::Seek(*ms), cx)
                    .justify_start()
                    .text_color(self.color(if current == n + 1 { 4 } else { 5 }))
                    .child(self.heading(text.clone(), 19.)),
            );
        }
        body
    }
    pub(super) fn panel(&self, p: Panel, cx: &mut Context<Self>) -> Div {
        let mut pane = self.card().w(px(380.)).h_full().p_4().gap_3().child(
            row()
                .justify_between()
                .child(self.heading(
                    match p {
                        Panel::Queue => self.tr("Queue", "キュー"),
                        Panel::Lyrics => self.tr("Lyrics", "歌詞"),
                        Panel::NowPlaying => self.tr("Now playing", "再生中"),
                    },
                    24.,
                ))
                .child(self.button("close-panel", Intent::Panel(p), cx).child("×")),
        );
        if p == Panel::Queue {
            let mut list = col().id("items").flex_1().overflow_y_scroll();
            for (n, e) in self.player.view.latest().queue.entries().iter().enumerate() {
                if let Some(i) = self
                    .player
                    .songs
                    .iter()
                    .position(|s| s.id as u64 == e.edition.0)
                {
                    list = list.child(
                        self.button(("queued", n), Intent::Play(i), cx)
                            .justify_start()
                            .gap_3()
                            .py_2()
                            .child(self.cover(i, 40.))
                            .child(self.player.songs[i].title.clone()),
                    );
                }
            }
            pane = pane.child(list);
        } else if let Some(i) = self.player.current() {
            pane = pane
                .child(self.cover(i, 320.))
                .child(self.heading(self.player.songs[i].title.clone(), 28.))
                .child(self.note(self.player.songs[i].artist.clone()));
            if p == Panel::Lyrics {
                pane = pane.child(self.lyric_lines(i, cx));
            }
        }
        pane
    }
    fn slider(
        &self,
        id: &'static str,
        position: f32,
        length: Option<u64>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let region = bounds.clone();
        let hit = canvas(move |area, _, _| region.set(area), |_, _, _, _| {})
            .absolute()
            .size_full();
        row()
            .id(id)
            .relative()
            .cursor_pointer()
            .h(px(22.))
            .child(hit)
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .bg(self.color(3))
                    .rounded_full()
                    .child(
                        div()
                            .h_full()
                            .w(relative(position.clamp(0., 1.)))
                            .bg(self.color(4))
                            .rounded_full(),
                    ),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                let b = bounds.get();
                let pct = (f32::from(e.position().x - b.origin.x)
                    / f32::from(b.size.width).max(1.))
                .clamp(0., 1.);
                this.act(
                    match length {
                        Some(ms) => Intent::Seek((ms as f32 * pct) as u64),
                        None => Intent::Volume((10000. * pct) as u16),
                    },
                    w,
                );
                cx.notify();
            }))
    }
    pub(super) fn player_bar(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let snapshot = self.player.view.latest();
        let mut bar = row()
            .gap_2()
            .h(px(70.))
            .px_3()
            .border_1()
            .border_color(self.color(3))
            .rounded(px(22.));
        let mut progress = row().h(px(26.)).gap_2().px_4();
        if let Some(i) = self.player.current() {
            let s = &self.player.songs[i];
            let length = s.duration as u64;
            let at = snapshot.position.elapsed.as_secs();
            bar = bar
                .child(
                    self.button("cover", Intent::Panel(Panel::NowPlaying), cx)
                        .child(self.cover(i, 46.)),
                )
                .child(
                    col()
                        .min_w_0()
                        .max_w(px(178.))
                        .child(div().truncate().child(s.title.clone()))
                        .child(self.note(s.artist.clone())),
                );
            progress = progress.child(self.note(clock(at)));
            let ms = (s.duration * 1000.) as u64;
            progress = progress.child(
                self.slider(
                    "seek",
                    snapshot.position.elapsed.as_secs_f32() / s.duration.max(0.1) as f32,
                    Some(ms),
                    cx,
                )
                .flex_1()
                .mx_3(),
            );
            progress = progress.child(self.note(format!("-{}", clock(length.saturating_sub(at)))));
        }
        bar = bar
            .child(div().flex_1())
            .child(self.icon("prev", "", Intent::Previous, cx))
            .child(self.icon(
                "toggle",
                if snapshot.phase == Phase::Playing {
                    ""
                } else {
                    ""
                },
                Intent::Toggle,
                cx,
            ))
            .child(self.icon("next", "", Intent::Next, cx))
            .child(div().flex_1());
        if width > 700. {
            bar = bar
                .child(self.icon("immersive", "", Intent::Go(Page::Immersive), cx))
                .child(self.icon("lyrics", "", Intent::Panel(Panel::Lyrics), cx))
                .child(self.icon("queue-bar", "", Intent::Panel(Panel::Queue), cx));
            if let Some(i) = self.player.current() {
                bar = bar.child(self.icon(
                    "heart",
                    if self.likes.contains(&i) {
                        ""
                    } else {
                        ""
                    },
                    Intent::Like(i),
                    cx,
                ));
            }
            let volume = self
                .slider("volume", snapshot.volume as f32 / 10000., None, cx)
                .w(px(92.));
            bar = bar.child(volume);
        }
        bar = bar.child(self.icon("mini", "", Intent::Mini, cx));
        col()
            .px_3()
            .pb_2()
            .flex_none()
            .child(progress.gap_0())
            .child(bar)
    }
}
fn clock(t: u64) -> String {
    format!("{}:{:02}", t / 60, t % 60)
}
