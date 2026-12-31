use super::*;
use echovault_providers::youtube::{self, Card, Kind, Song};
mod browse;

#[derive(Default)]
pub struct Search {
    all: bool,
    shelves: Option<Vec<youtube::Shelf>>,
    explore: Option<Task<()>>,
    browse: browse::Browse,
    epoch: u64,
    job: Option<Task<()>>,
    query: String,
    results: Option<Vec<Song>>,
    artwork: Option<Task<()>>,
    pub covers: std::collections::HashMap<echovault_domain::SourceId, Arc<RenderImage>>,
}
impl Shell {
    pub fn search_youtube(&mut self, cx: &mut Context<Self>) {
        if self.player.fixture {
            return;
        }
        let query = self.query.trim().to_owned();
        if self.youtube.query == query
            && (self.youtube.job.is_some() || self.youtube.results.is_some())
        {
            return;
        }
        self.youtube.job.take();
        self.youtube.all = false;
        self.youtube.epoch += 1;
        let epoch = self.youtube.epoch;
        self.youtube.query = query.clone();
        self.youtube.results = None;
        self.youtube.browse.reset_search();
        self.refresh_covers(cx);
        cx.notify();
        if query.is_empty() || query.chars().count() > 200 || self.player.fixture {
            return;
        }
        self.search_cards(cx);
        let ja = self.ja;
        self.youtube.job = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let results = cx
                .background_executor()
                .spawn(async move { youtube::search(&query, ja) })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                if s.youtube.epoch != epoch {
                    return;
                }
                s.youtube.results = results;
                s.youtube.job.take();
                s.refresh_covers(cx);
                cx.notify();
            });
        }));
    }
    pub fn load_explore(&mut self, cx: &mut Context<Self>) {
        if self.player.fixture || self.youtube.shelves.is_some() || self.youtube.explore.is_some() {
            return;
        }
        let ja = self.ja;
        self.youtube.explore = Some(cx.spawn(async move |this, cx| {
            let shelves = cx
                .background_executor()
                .spawn(async move { youtube::explore(ja) })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                s.youtube.shelves = Some(shelves);
                s.youtube.explore.take();
                s.refresh_covers(cx);
                cx.notify();
            });
        }));
    }
    fn play_youtube(&mut self, index: usize, action: Action, cx: &mut Context<Self>) {
        let songs = if let Action::Shelf(n) = action {
            self.youtube
                .shelves
                .as_ref()
                .and_then(|v| v.get(n))
                .map(|s| &s.songs)
        } else if let Page::YoutubeDetail(id) = self.page {
            self.youtube.browse.detail(id).map(|d| &d.tracks)
        } else {
            self.youtube.results.as_ref()
        };
        let Some(songs) = songs else {
            return;
        };
        let Some(song) = songs.get(index) else { return };
        let tracks = if matches!(action, Action::Play | Action::Shelf(_)) {
            songs.as_slice()
        } else {
            std::slice::from_ref(song)
        };
        let Ok(records) = self.player.db.remember_queue(
            tracks
                .iter()
                .map(|track| (track.source(), track.title.as_str(), track.artist.as_str())),
        ) else {
            self.player.error = Some(
                self.tr("Could not save the queue.", "キューを保存できません。")
                    .into(),
            );
            cx.notify();
            return;
        };
        let mut entries = Vec::with_capacity(records.len());
        for record in records {
            entries.push(self.player.catalog_entry(&record));
            self.player.catalog.insert(record.source.clone(), record);
        }
        let command = match action {
            Action::Play | Action::Shelf(_) => {
                self.home_data.forget_queue();
                let Some(queue) = echovault_core::Queue::collection(
                    entries,
                    index,
                    self.player.view.latest().queue.repeat(),
                ) else {
                    return;
                };
                Command::PlayQueue(Arc::new(queue))
            }
            Action::Next => Command::PlayNext(entries.remove(0)),
            Action::Queue => Command::Enqueue(entries.remove(0)),
        };
        self.player.send(command);
        cx.notify();
    }
    pub fn youtube_page(&self, cx: &mut Context<Self>) -> Div {
        let mut page = col()
            .gap_4()
            .child(self.heading("YouTube Music", 42.))
            .child(self.note(self.tr(
                "Search YouTube Music from the search bar at the top. It works without signing in.",
                "YouTube Music の曲は上の検索バーから検索できます。ログインなしで利用できます。",
            )));
        if self.player.fixture && self.youtube.shelves.is_none() {
            return page;
        }
        let Some(shelves) = &self.youtube.shelves else {
            return page.child(self.note(self.tr("Loading…", "読み込み中…")));
        };
        if shelves.is_empty() {
            return page.child(
                row()
                    .gap_3()
                    .child(self.note(self.tr(
                        "Couldn’t reach YouTube Music.",
                        "YouTube Music に接続できません。",
                    )))
                    .child(
                        row()
                            .id("yt-retry")
                            .cursor_pointer()
                            .child(self.tr("Retry", "再試行"))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.youtube.shelves = None;
                                s.load_explore(cx);
                                cx.notify();
                            })),
                    ),
            );
        }
        for (n, shelf) in shelves.iter().enumerate() {
            let mut cards = row()
                .id(("yt-shelf", n))
                .items_start()
                .w_full()
                .gap_1()
                .overflow_x_scroll();
            for (i, song) in shelf.songs.iter().enumerate() {
                let hover = self.color(2);
                cards = cards.child(
                    col()
                        .id(("yt-card", n * 100 + i))
                        .cursor_pointer()
                        .p_3()
                        .gap_2()
                        .w(px(176.))
                        .flex_none()
                        .rounded_lg()
                        .hover(move |s| s.bg(hover))
                        .child(self.catalog_tile(&song.source(), 152.))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(song.title.clone()),
                        )
                        .child(self.note(song.artist.clone()))
                        .on_click(
                            cx.listener(move |s, _, _, cx| s.play_youtube(i, Action::Shelf(n), cx)),
                        ),
                );
            }
            page = page.child(self.heading(shelf.title.clone(), 22.));
            if !shelf.songs.is_empty() {
                page = page.child(cards);
            }
            if !shelf.cards.is_empty() {
                page = page.child(self.youtube_cards(n, &shelf.cards, cx));
            }
        }
        page
    }
    pub fn youtube_results(&self, cx: &mut Context<Self>) -> Option<Div> {
        let state = &self.youtube;
        if state.query != self.query || state.query.is_empty() || state.query.chars().count() > 200
        {
            return None;
        }
        let rows = self.youtube_song_results(cx);
        if rows.is_none() && state.browse.empty() {
            return None;
        }
        let body = col()
            .flex_none()
            .gap_2()
            .child(self.note("YouTube Music"))
            .children(rows);
        Some(self.youtube_card_sections(body, &state.browse.results, cx))
    }
    fn youtube_song_results(&self, cx: &mut Context<Self>) -> Option<Div> {
        let state = &self.youtube;
        let body = col().flex_none();
        if state.job.is_some() {
            return Some(body.child(self.note(self.tr("Loading…", "読み込み中…"))));
        }
        let Some(songs) = &state.results else {
            return Some(
                body.child(
                    row()
                        .gap_3()
                        .child(self.note(self.tr(
                            "Couldn’t reach YouTube Music.",
                            "YouTube Music に接続できません。",
                        )))
                        .child(
                            row()
                                .id("retry-yt-search")
                                .cursor_pointer()
                                .child(self.tr("Retry", "再試行"))
                                .on_click(cx.listener(|s, _, _, cx| s.search_youtube(cx))),
                        ),
                ),
            );
        };
        if songs.is_empty() {
            return None;
        }
        Some(self.youtube_tracks(body, songs, !state.all, cx))
    }
    fn youtube_tracks(
        &self,
        mut body: Div,
        songs: &[Song],
        preview: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let hover = self.color(2);
        let snapshot = self.player.view.latest();
        for (i, song) in songs
            .iter()
            .take(if preview { 5 } else { usize::MAX })
            .enumerate()
        {
            let source = song.source();
            let current = snapshot.entry.as_ref().is_some_and(|e| e.source == source);
            body = body.child(
                row()
                    .gap_2()
                    .child(
                        row()
                            .flex_1()
                            .min_w_0()
                            .id(("yt-song", i))
                            .cursor_pointer()
                            .p_2()
                            .gap_3()
                            .rounded_lg()
                            .hover(move |style| style.bg(hover))
                            .when(current, |r| r.text_color(self.color(9)))
                            .child(self.catalog_tile(&source, 44.))
                            .child(
                                col()
                                    .min_w_0()
                                    .flex_1()
                                    .child(div().truncate().child(song.title.clone()))
                                    .child(self.note(song.artist.clone())),
                            )
                            .child(self.note(song.album.clone()).flex_1().min_w_0())
                            .child(self.note(song.time.clone()))
                            .on_click(
                                cx.listener(move |s, _, _, cx| s.play_youtube(i, Action::Play, cx)),
                            ),
                    )
                    .when_some(song.artist_page.clone(), |r, artist| {
                        let label = self.tr("Go to artist", "アーティストへ移動");
                        r.child(
                            row()
                                .id(("yt-artist", i))
                                .cursor_pointer()
                                .size(px(32.))
                                .justify_center()
                                .rounded_full()
                                .hover(move |style| style.bg(hover))
                                .tooltip(move |_, cx| cx.new(|_| Tip(label)).into())
                                .child(
                                    svg()
                                        .data(icons::USER.as_bytes())
                                        .size(px(16.))
                                        .text_color(self.color(5)),
                                )
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.open_youtube_card(artist.clone(), w, cx)
                                })),
                        )
                    })
                    .children(
                        [
                            (
                                "yt-next",
                                Action::Next,
                                icons::LIST_MUSIC,
                                self.tr("Play next", "次に再生"),
                            ),
                            (
                                "yt-queue",
                                Action::Queue,
                                icons::PLUS,
                                self.tr("Add to queue", "キューに追加"),
                            ),
                        ]
                        .map(|(id, action, icon, label)| {
                            row()
                                .id((id, i))
                                .cursor_pointer()
                                .size(px(32.))
                                .justify_center()
                                .rounded_full()
                                .hover(move |style| style.bg(hover))
                                .tooltip(move |_, cx| cx.new(|_| Tip(label)).into())
                                .child(
                                    svg()
                                        .data(icon.as_bytes())
                                        .size(px(16.))
                                        .text_color(self.color(5)),
                                )
                                .on_click(
                                    cx.listener(move |s, _, _, cx| s.play_youtube(i, action, cx)),
                                )
                        }),
                    ),
            );
        }
        if preview && songs.len() > 5 {
            body = body.child(
                row()
                    .id("show-yt")
                    .cursor_pointer()
                    .p_2()
                    .child(self.tr("See all songs", "すべての曲を見る"))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.youtube.all = true;
                        cx.notify();
                    })),
            )
        }
        body
    }
}

#[derive(Clone, Copy)]
enum Action {
    Shelf(usize),
    Play,
    Next,
    Queue,
}
#[cfg(feature = "snapshots")]
pub fn verify(stage: u32, w: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(w,move|s,w,cx|{
        assert!(s.player.fixture);
        let mut next=stage+1;
        match stage{
            0=>{
                let songs=(0..8).map(Song::fixture).collect::<Vec<_>>();
                s.youtube.browse.results=vec![Card::fixture(Kind::Album,"Still Water"),Card::fixture(Kind::Artist,"June Lake")];
                s.youtube.shelves=Some(vec![youtube::Shelf{title:"Quick picks".into(),songs:songs.clone(),cards:vec![]}]);
                s.youtube.results=Some(songs);
                s.act(Intent::Go(Page::Youtube),w);
            }
            5=>{
                capture(w,"youtube-shelf");
                s.act(Intent::Go(Page::Search),w);
                s.query="Evening sky".into();
                s.youtube.query=s.query.clone();
                s.editor.set(s.query.clone());
            }
            10=>{
                capture(w,"youtube-search");
                s.play_youtube(2,Action::Play,cx);
                s.play_youtube(2,Action::Next,cx);
                s.play_youtube(5,Action::Queue,cx);
                s.act(Intent::Queue(0),w);
                s.layout.panel=Some(Panel::Queue);
            }
            11..=160 if s.player.view.latest().queue.entries().len()==11=>{
                let snap=s.player.view.latest();
                let entries=snap.queue.entries();
                assert_eq!(snap.queue.current_index(),Some(2));
                assert_eq!(entries[2].source,entries[3].source);
                assert_ne!(entries[2].occurrence,entries[3].occurrence);
                assert_eq!(entries[10].source.provider(),echovault_domain::Source::Local);
                assert_eq!(snap.phase,Phase::Failed(echovault_domain::PlaybackError::Unsupported));
                next=161;
            }
            160=>panic!("queue commands timed out"),
            165=>{
                capture(w,"youtube-queue");
                s.layout.panel=None;
                let album=s.youtube.browse.results[0].clone();
                s.open_youtube_card(album,w,cx);
                let mut tracks=s.youtube.results.clone().unwrap();
                tracks[5]=tracks[1].clone();
                s.youtube.browse.loaded=Some(youtube::Detail{tracks,related:vec![]});
            }
            170=>{
                capture(w,"youtube-album");
                s.play_youtube(5,Action::Play,cx);
            }
            171..=300 if s.player.view.latest().queue.entries().len()==8=>{
                let snap=s.player.view.latest();
                assert_eq!(snap.queue.current_index(),Some(5));
                assert_eq!(snap.queue.entries()[1].source,snap.queue.entries()[5].source);
                assert_ne!(snap.queue.entries()[1].occurrence,snap.queue.entries()[5].occurrence);
                s.act(Intent::Back,w);
                assert_eq!(s.page,Page::Search);
                s.act(Intent::Forward,w);
                assert_eq!(s.page,Page::YoutubeDetail(0));
                next=301;
            }
            300=>panic!("album queue timed out"),
            301=>{
                let artist=s.youtube.results.as_ref().unwrap()[0].artist_page.clone().unwrap();
                s.open_youtube_card(artist,w,cx);
                s.youtube.browse.loaded=Some(youtube::Detail{tracks:s.youtube.results.clone().unwrap(),related:vec![s.youtube.browse.results[0].clone()]});
            }
            306=>{
                capture(w,"youtube-artist");
                SIGN_IN_CHECK_PASSED.store(true,std::sync::atomic::Ordering::Relaxed);
                println!("PASS GPUI shelves, search, album, navigation, queue selection, duplicate occurrences and local append. No streams.");
                cx.quit();return
            }
            _=>{}
        }
        cx.notify();verify(next,w,cx);
    });
}
struct Tip(&'static str);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x242424))
            .text_color(rgb(0xffffff))
            .px_2()
            .py_1()
            .rounded_md()
            .child(self.0)
    }
}
