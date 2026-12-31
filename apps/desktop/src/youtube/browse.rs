use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Browse {
    pub(super) results: Vec<Card>,
    searches: Vec<Task<()>>,
    history: Vec<Card>,
    current: Option<usize>,
    visible: usize,
    request: Option<Task<()>>,
    pub(super) loaded: Option<youtube::Detail>,
    covers: HashMap<String, Arc<RenderImage>>,
}
impl Browse {
    pub(super) fn reset_search(&mut self) {
        self.results.clear();
        self.searches.clear();
    }
    pub(super) fn empty(&self) -> bool {
        self.results.is_empty()
    }
    pub(super) fn detail(&self, id: usize) -> Option<&youtube::Detail> {
        self.loaded.as_ref().filter(|_| self.current == Some(id))
    }
}

impl Shell {
    pub(super) fn search_cards(&mut self, cx: &mut Context<Self>) {
        let epoch = self.youtube.epoch;
        let ja = self.ja;
        for kind in [Kind::Album, Kind::Artist] {
            let query = self.youtube.query.clone();
            self.youtube
                .browse
                .searches
                .push(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(400))
                        .await;
                    let cards = cx
                        .background_executor()
                        .spawn(async move { youtube::search_cards(&query, ja, kind) })
                        .await;
                    apple_web::wait_for_window(cx).await;
                    let _ = this.update(cx, |s, cx| {
                        if s.youtube.epoch == epoch && !cards.is_empty() {
                            s.youtube.browse.results.extend(cards);
                            s.refresh_covers(cx);
                            cx.notify();
                        }
                    });
                }));
        }
    }

    pub(super) fn open_youtube_card(&mut self, card: Card, w: &mut Window, cx: &mut Context<Self>) {
        let history = &mut self.youtube.browse.history;
        let id = history
            .iter()
            .position(|item| item.key() == card.key())
            .unwrap_or_else(|| {
                history.push(card);
                history.len() - 1
            });
        self.act(Intent::Go(Page::YoutubeDetail(id)), w);
        self.load_youtube_detail(id, cx);
        cx.notify();
    }
    pub fn load_youtube_detail(&mut self, id: usize, cx: &mut Context<Self>) {
        let state = &mut self.youtube.browse;
        if state.current == Some(id) {
            return;
        }
        let Some(card) = state.history.get(id).cloned() else {
            return;
        };
        state.current = Some(id);
        state.visible = 100;
        state.loaded = None;
        if self.player.fixture {
            return;
        }
        let ja = self.ja;
        state.request = Some(cx.spawn(async move |this, cx| {
            let detail = cx
                .background_executor()
                .spawn(async move { youtube::details(&card, ja) })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                if s.youtube.browse.current == Some(id) {
                    s.youtube.browse.loaded = detail;
                    s.youtube.browse.request.take();
                    s.refresh_covers(cx);
                    cx.notify();
                }
            });
        }));
        self.refresh_covers(cx);
        cx.notify();
    }
    fn youtube_art(&self, card: &Card, size: f32) -> Div {
        let radius = if card.kind == Kind::Artist {
            size / 2.
        } else {
            size / 12.
        };
        let art = row()
            .size(px(size))
            .flex_none()
            .rounded(px(radius))
            .overflow_hidden()
            .justify_center()
            .bg(self.color(3));
        if let Some(image) = self.youtube.browse.covers.get(card.key()) {
            art.child(img(image.clone()).size_full().rounded(px(radius)))
        } else {
            art.child(
                svg()
                    .data(icons::MUSIC_2.as_bytes())
                    .size(px(size * 0.42))
                    .text_color(self.color(5)),
            )
        }
    }
    pub(super) fn youtube_cards(
        &self,
        n: usize,
        cards: &[Card],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let hover = self.color(2);
        row()
            .id(("yt-entities", n))
            .items_start()
            .w_full()
            .gap_1()
            .overflow_x_scroll()
            .children(cards.iter().cloned().enumerate().map(|(i, card)| {
                col()
                    .id(("yt-entity", n * 100 + i))
                    .cursor_pointer()
                    .p_3()
                    .gap_2()
                    .w(px(176.))
                    .flex_none()
                    .rounded_lg()
                    .hover(move |s| s.bg(hover))
                    .child(self.youtube_art(&card, 152.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(card.title.clone()),
                    )
                    .child(self.note(card.subtitle.clone()))
                    .on_click(
                        cx.listener(move |s, _, w, cx| s.open_youtube_card(card.clone(), w, cx)),
                    )
            }))
    }
    pub(super) fn youtube_card_sections(
        &self,
        mut body: Div,
        cards: &[Card],
        cx: &mut Context<Self>,
    ) -> Div {
        for (n, (kind, label)) in [
            (Kind::Album, self.tr("Albums", "アルバム")),
            (Kind::Artist, self.tr("Artists", "アーティスト")),
            (Kind::Playlist, self.tr("Playlists", "プレイリスト")),
        ]
        .into_iter()
        .enumerate()
        {
            let group = cards
                .iter()
                .filter(|c| c.kind == kind)
                .cloned()
                .collect::<Vec<_>>();
            if !group.is_empty() {
                body = body
                    .child(self.heading(label, 22.))
                    .child(self.youtube_cards(n, &group, cx));
            }
        }
        body
    }
    pub fn youtube_detail(&self, id: usize, cx: &mut Context<Self>) -> Div {
        let state = &self.youtube.browse;
        let mut body = col().gap_4();
        let Some(card) = state.history.get(id) else {
            return body;
        };
        let artist = card.kind == Kind::Artist;
        let detail = state.detail(id);
        let mut heading = if artist {
            col().items_start().gap_3()
        } else {
            row().justify_between().gap_3()
        };
        heading = heading
            .flex_1()
            .min_w_0()
            .child(self.heading(card.title.clone(), 42.));
        if detail.is_some_and(|d| !d.tracks.is_empty()) {
            heading = heading.child(
                row()
                    .id("yt-play-all")
                    .cursor_pointer()
                    .px_4()
                    .py_2()
                    .rounded_full()
                    .bg(self.color(9))
                    .text_color(self.color(0))
                    .child(self.tr("Play", "再生"))
                    .on_click(cx.listener(|s, _, _, cx| s.play_youtube(0, Action::Play, cx))),
            );
        }
        body = body.child(
            row()
                .gap_4()
                .when(artist, |r| r.child(self.youtube_art(card, 180.)))
                .child(heading),
        );
        if state.current != Some(id) || state.request.is_some() {
            return body.child(self.note(self.tr("Loading…", "読み込み中…")));
        }
        let Some(detail) = detail else {
            return body.child(
                row()
                    .gap_3()
                    .child(self.note(self.tr(
                        "Couldn’t reach YouTube Music.",
                        "YouTube Music に接続できません。",
                    )))
                    .child(
                        row()
                            .id("yt-detail-retry")
                            .cursor_pointer()
                            .child(self.tr("Retry", "再試行"))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.youtube.browse.current = None;
                                s.load_youtube_detail(id, cx);
                            })),
                    ),
            );
        };
        if detail.tracks.is_empty() && detail.related.is_empty() {
            return body.child(self.note(self.tr("No songs", "曲がありません")));
        }
        if !detail.tracks.is_empty() {
            if artist {
                body = body.child(self.heading(self.tr("Top songs", "人気の曲"), 22.));
            }
            let count = state.visible.min(detail.tracks.len());
            body = body.child(self.youtube_tracks(
                col().flex_none(),
                &detail.tracks[..count],
                false,
                cx,
            ));
            if count < detail.tracks.len() {
                body = body.child(
                    row()
                        .id("yt-more-tracks")
                        .cursor_pointer()
                        .p_2()
                        .child(self.tr("Load more", "さらに読み込む"))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.youtube.browse.visible += 100;
                            s.refresh_covers(cx);
                            cx.notify();
                        })),
                );
            }
        }
        self.youtube_card_sections(body, &detail.related, cx)
    }
}

#[derive(Clone)]
enum Artwork {
    Song(Song),
    Card(Card),
}
impl Artwork {
    fn key(&self) -> Option<youtube::Thumbnail> {
        match self {
            Self::Song(song) => song.artwork(),
            Self::Card(card) => card.artwork(),
        }
    }
    fn decode(&self) -> Option<Arc<RenderImage>> {
        let bytes = match self {
            Self::Song(song) => song.cover(),
            Self::Card(card) => card.cover(),
        }?;
        apple::decode_cover(bytes)
    }
}
impl Shell {
    pub(super) fn refresh_covers(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.youtube;
        state.artwork.take();
        if self.player.fixture {
            return;
        }
        let mut work = Vec::new();
        let mut songs = HashSet::new();
        let mut cards = HashSet::new();
        let detail = state.browse.loaded.as_ref();
        let active = state
            .browse
            .current
            .and_then(|i| state.browse.history.get(i));
        for card in active
            .into_iter()
            .chain(detail.into_iter().flat_map(|d| &d.related))
            .chain(&state.browse.results)
            .chain(state.shelves.iter().flatten().flat_map(|s| &s.cards))
        {
            if cards.insert(card.key().to_owned()) && !state.browse.covers.contains_key(card.key())
            {
                work.push(Artwork::Card(card.clone()));
            }
        }
        let mut missing = Vec::new();
        for song in detail
            .into_iter()
            .flat_map(|d| &d.tracks)
            .take(state.browse.visible)
            .chain(state.results.iter().flatten())
            .chain(state.shelves.iter().flatten().flat_map(|s| &s.songs))
        {
            if songs.insert(song.source()) && !state.covers.contains_key(&song.source()) {
                missing.push(Artwork::Song(song.clone()));
            }
        }
        let split = missing.len().min(5);
        missing.splice(split..split, work);
        // Album tracks often share a single thumbnail. Fetch and decode it once.
        let mut groups: Vec<Vec<Artwork>> = Vec::new();
        let mut index = HashMap::new();
        for item in missing {
            let Some(key) = item.key() else { continue };
            let i = *index.entry(key).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[i].push(item);
        }
        let queue = self.player.view.latest();
        songs.extend(
            queue
                .queue
                .entries()
                .iter()
                .take(50)
                .map(|e| e.source.clone()),
        );
        state.covers.retain(|id, image| {
            let keep = songs.contains(id);
            if !keep {
                cx.drop_image(image.clone(), None);
            }
            keep
        });
        state.browse.covers.retain(|id, image| {
            let keep = cards.contains(id);
            if !keep {
                cx.drop_image(image.clone(), None);
            }
            keep
        });
        state.artwork = Some(cx.spawn(async move |this, cx| {
            for batch in groups.chunks(4) {
                let tasks = batch
                    .iter()
                    .cloned()
                    .map(|item| {
                        cx.background_executor().spawn(async move {
                            let image = item[0].decode();
                            (item, image)
                        })
                    })
                    .collect::<Vec<_>>();
                for task in tasks {
                    let (group, Some(image)) = task.await else {
                        continue;
                    };
                    apple_web::wait_for_window(cx).await;
                    if this
                        .update(cx, |s, cx| {
                            for item in group {
                                match item {
                                    Artwork::Song(song) => {
                                        s.youtube.covers.insert(song.source(), image.clone());
                                    }
                                    Artwork::Card(card) => {
                                        s.youtube
                                            .browse
                                            .covers
                                            .insert(card.key().to_owned(), image.clone());
                                    }
                                }
                            }
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            }
        }));
    }
}
