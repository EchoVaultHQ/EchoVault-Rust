use super::*;

impl Shell {
    pub(super) fn filtered(&self) -> Vec<usize> {
        if let Page::Genre(n) = self.page {
            return self
                .insights
                .genres
                .get(n)
                .map(|t| t.1.clone())
                .unwrap_or_default();
        }
        if let Page::Country(c) = self.page {
            return self.countries.groups.get(&c).cloned().unwrap_or_default();
        }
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
        if let Some(ids) = self.browse.tracks(&self.player.songs, self.page) {
            return ids.to_vec();
        }
        if self.page == Page::Liked {
            let liked = self
                .likes
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>();
            return self
                .browse
                .titles
                .iter()
                .copied()
                .filter(|i| liked.contains(i))
                .collect();
        }
        self.browse.titles.clone()
    }
    pub(super) fn track(&self, i: usize, n: usize, width: f32, cx: &mut Context<Self>) -> Div {
        let s = &self.player.songs[i];
        row()
            .w(px((width - 50.).max(120.)))
            .h(px(62.))
            .gap_3()
            .border_b_1()
            .border_color(self.color(3))
            .child(
                self.button(("track", n), Intent::PlayRow(n), cx)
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
            Country(c) => String::from_utf8_lossy(&c).to_string(),
            Genre(n) => self
                .insights
                .genres
                .get(n)
                .map(|t| t.0.clone())
                .unwrap_or_default(),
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
        let ids = self.filtered();
        let count = ids.len();
        let mut body = col().p_6().size_full().gap_4().child(
            row()
                .gap_3()
                .child(self.heading(title, 46.))
                .child(self.note(count.to_string())),
        );
        if matches!(self.page, Country(_) | Genre(_)) && !ids.is_empty() {
            body = body.child(
                row()
                    .gap_2()
                    .child(
                        self.button("return-insights", Intent::Back, cx)
                            .px_3()
                            .py_2()
                            .child(self.tr("Back", "戻る")),
                    )
                    .child(
                        self.button("play-all", Intent::PlayRow(0), cx)
                            .px_4()
                            .py_2()
                            .bg(self.color(4))
                            .text_color(self.color(0))
                            .child(self.tr("Play all", "すべて再生")),
                    ),
            );
        }
        if self.page == Search && self.searching {
            return body.child(self.note(self.tr("Searching…", "検索中…")));
        }
        if ids.is_empty() {
            return body.child(self.note(self.tr("No results", "結果がありません")));
        }
        body.child(
            uniform_list(
                "collection",
                count,
                cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|n| s.track(ids[n], n, width, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0()
            .w_full(),
        )
    }
    fn update_library(&mut self, update: runtime::Update, cx: &mut Context<Self>) {
        self.player.songs = update.songs;
        for image in std::mem::replace(&mut self.player.images, update.images).into_values() {
            cx.drop_image(image, None);
        }
        self.player.lyrics = update.lyrics;
        self.browse = browse::Browse::load(&self.player);
        self.countries = countries::Countries::load(&self.player);
        self.likes = self.player.liked();
        self.home_data.reload(&self.player);
        self.enter_detail();
        if self.page == Page::Stats {
            self.insights = insights::Stats::read(&self.player, &self.countries);
        }
        if self.page == Page::Search {
            self.request_search(self.expanded, cx);
        }
        cx.notify();
    }
    pub fn check_folders(&mut self, cx: &mut Context<Self>) {
        if self.player.fixture
            || self.scanning.is_some()
            || self.watching
            || std::time::Instant::now() < self.watch_after
        {
            return;
        }
        self.watching = true;
        let importer = self.player.importer();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { importer(None) })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                s.watching = false;
                s.watch_after = std::time::Instant::now() + Duration::from_secs(15);
                if let Ok(Some(update)) = result
                    && s.scanning.is_none()
                {
                    s.update_library(update, cx);
                }
            });
        })
        .detach();
    }
    fn scan_folders(&mut self, roots: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        if self.scanning.is_some() || roots.is_empty() {
            return;
        }
        let progress = Arc::new(runtime::Progress::default());
        self.scanning = Some(progress.clone());
        self.scan_result = None;
        let before = self.player.songs.len();
        let importer = self.player.importer();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let task = progress.clone();
            let result = cx
                .background_executor()
                .spawn(async move { importer(Some((roots, task))) })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                s.scanning = None;
                let status = if progress.cancelled() {
                    s.tr("Scan canceled", "スキャンをキャンセルしました")
                } else {
                    s.tr("Scan complete", "スキャン完了")
                };
                match result {
                    Ok(Some(update)) => {
                        let added = update.songs.len().saturating_sub(before);
                        s.update_library(update, cx);
                        s.player.error = None;
                        let checked = progress.counts().0;
                        s.scan_result = Some(if s.ja {
                            format!("{status} · {checked} 件確認、{added} 曲追加")
                        } else {
                            format!("{status} · {checked} checked, {added} added")
                        });
                    }
                    _ => {
                        s.player.error = Some(
                            s.tr(
                                "Scan incomplete. Check folder access and try again.",
                                "スキャン未完了。フォルダへのアクセスを確認してください。",
                            )
                            .into(),
                        )
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn media(&self, cx: &mut Context<Self>) -> Div {
        let roots = self.player.db.watched_roots().unwrap_or_default();
        let mut head = row()
            .gap_3()
            .flex_wrap()
            .child(self.heading(self.tr("Library folders", "ライブラリフォルダ"), 38.))
            .child(div().flex_1());
        if let Some(progress) = &self.scanning {
            let cancel = progress.clone();
            head = head.child(
                row()
                    .id("cancel-scan")
                    .cursor_pointer()
                    .child(if progress.cancelled() {
                        self.tr("Canceling…", "キャンセル中…")
                    } else {
                        self.tr("Cancel scan", "キャンセル")
                    })
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cancel.cancel();
                        cx.notify();
                    })),
            );
        } else {
            if !roots.is_empty() {
                let folders = roots.clone();
                head = head.child(
                    row()
                        .id("rescan-all")
                        .cursor_pointer()
                        .rounded_full()
                        .px_4()
                        .py_2()
                        .bg(self.color(2))
                        .child(self.tr("Rescan all", "すべて再スキャン"))
                        .on_click(
                            cx.listener(move |s, _, _, cx| s.scan_folders(folders.clone(), cx)),
                        ),
                );
            }
            head = head.child(
                row()
                    .id("add")
                    .cursor_pointer()
                    .rounded_full()
                    .px_4()
                    .h(px(44.))
                    .bg(self.color(4))
                    .text_color(self.color(0))
                    .child(self.tr("+ Add folder", "＋ フォルダを追加"))
                    .on_click(cx.listener(|_, _, _, cx| {
                        let prompt = cx.prompt_for_paths(PathPromptOptions {
                            files: false,
                            directories: true,
                            multiple: false,
                            prompt: None,
                        });
                        cx.spawn(async move |this, cx| {
                            let Ok(Ok(Some(paths))) = prompt.await else {
                                return;
                            };
                            apple_web::wait_for_window(cx).await;
                            let _ = this.update(cx, |s, cx| s.scan_folders(paths, cx));
                        })
                        .detach();
                    })),
            );
        }
        let mut body=col().gap_5().child(head).child(div().text_color(self.color(5)).child(self.tr(
            "Folders you add are scanned for music, including every subfolder, and watched for changes. Your files are never moved, changed or deleted.",
            "追加したフォルダ内の音楽をサブフォルダも含めてスキャンし、変更を監視します。ファイルを移動・変更・削除することはありません。")));
        if let Some(progress) = &self.scanning {
            let (checked, total) = progress.counts();
            let ratio = if total > 0 {
                (checked as f32 / total as f32).min(1.)
            } else {
                0.
            };
            body = body.child(
                col()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
                            .rounded_full()
                            .h(px(5.))
                            .bg(self.color(2))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(relative(ratio))
                                    .bg(self.color(9)),
                            ),
                    )
                    .child(self.note(format!(
                        "{} {checked} / {total} · {:.0}%",
                        self.tr("Scanning", "スキャン中"),
                        100. * ratio
                    ))),
            );
        }
        if let Some(result) = &self.scan_result {
            body = body.child(
                row().justify_between().child(result.clone()).child(
                    row()
                        .id("dismiss-result")
                        .cursor_pointer()
                        .child(self.tr("Dismiss", "閉じる"))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.scan_result = None;
                            cx.notify();
                        })),
                ),
            );
        }
        for (i, path) in roots.iter().enumerate() {
            let folder = path.clone();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            body = body.child(
                row()
                    .gap_3()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(name)
                            .child(self.note(path.display().to_string())),
                    )
                    .when(self.scanning.is_none(), |r| {
                        r.child(
                            row()
                                .id(("rescan-folder", i))
                                .cursor_pointer()
                                .py_2()
                                .child(self.tr("Rescan", "再スキャン"))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.scan_folders(vec![folder.clone()], cx)
                                })),
                        )
                    }),
            );
        }
        if let Some(error) = &self.player.error {
            body = body.child(self.note(error.clone()));
        }
        body
    }
    pub(super) fn content(&self, width: f32, cx: &mut Context<Self>) -> Div {
        use Page::*;
        let page = match self.page {
            Home => self.home(width, cx),
            Map => return self.map_view(width, cx),
            Stats => self.stats_page(width, cx),
            Playlists => self.playlists_page(cx),
            Library | Artists => return self.grid_page(width, cx),
            Artist(_) | Album(_) => return self.detail_page(width, cx),
            Search if !self.expanded => return self.search_page(width, cx),
            Country(_) | Genre(_) | Songs | Search | Liked | Playlist(_) => {
                return self.collection(width, cx);
            }
            Youtube => self.youtube_page(cx),
            YoutubeDetail(id) => self.youtube_detail(id, cx),
            Apple => {
                if let Some(child) = self.apple_child(cx) {
                    return child;
                }
                self.apple_page(width, cx)
            }
            Media => self.media(cx),
            Enhance => col()
                .child(self.heading("Enhance", 42.))
                .child(self.note(self.tr("Unavailable", "利用できません"))),
            Profile | Settings => return self.settings_page(width, cx),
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
                self.button(
                    ("line", n),
                    Intent::LyricSeek(self.player.songs[i].id, *ms),
                    cx,
                )
                .justify_start()
                .text_color(self.color(if current == n + 1 { 4 } else { 5 }))
                .child(self.heading(text.clone(), 19.)),
            );
        }
        body
    }
}
fn clock(t: u64) -> String {
    format!("{}:{:02}", t / 60, t % 60)
}
