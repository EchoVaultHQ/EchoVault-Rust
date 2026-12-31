use super::*;
use echovault_apple_music::library::SearchGroup;

#[derive(Default)]
pub(super) struct Search {
    query: String,
    job: Option<Task<()>>,
    groups: Vec<SearchGroup>,
    failed: bool,
    all: bool,
}

impl Shell {
    pub fn search_apple(&mut self, cx: &mut Context<Self>) {
        let library = &mut self.apple.library;
        library.search = Default::default();
        let Some(session) = library.session.clone() else {
            return;
        };
        let query = self.query.clone();
        if self.player.fixture || query.is_empty() || query.chars().count() > 200 {
            return;
        }
        library.search.query = query.clone();
        library.search.job = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let term = query.clone();
            let result = cx
                .background_executor()
                .spawn(async move { session.search(&term) })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                let library = &mut s.apple.library;
                if library.search.query != query || library.session.is_none() {
                    return;
                }
                library.search.job.take();
                match result {
                    Ok(groups) => library.search.groups = groups,
                    Err(problem @ (ApiError::Developer | ApiError::Authorization)) => {
                        library.failed(problem);
                        if problem == ApiError::Authorization && remember(None).is_err() {
                            library.error = Some(Issue::Storage);
                        }
                    }
                    Err(_) => library.search.failed = true,
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub fn apple_results(&self, cx: &mut Context<Self>) -> Option<Div> {
        let library = &self.apple.library;
        let session = library.session.as_ref()?;
        let state = &library.search;
        if self.query.is_empty() || state.query != self.query {
            return None;
        }
        let mut body = col().flex_none().gap_2().child(self.note("Apple Music"));
        if state.job.is_some() {
            return Some(body.child(self.note(self.tr("Loading…", "読み込み中…"))));
        }
        if state.failed {
            return Some(
                body.child(
                    row()
                        .gap_3()
                        .child(self.note(self.tr(
                            "Couldn’t reach Apple Music.",
                            "Apple Music に接続できません。",
                        )))
                        .child(
                            row()
                                .id("apple-search-retry")
                                .cursor_pointer()
                                .child(self.tr("Retry", "再試行"))
                                .on_click(cx.listener(|s, _, _, cx| s.search_apple(cx))),
                        ),
                ),
            );
        }
        if state.groups.is_empty() {
            return None;
        }
        let mut index = 0usize;
        for group in &state.groups {
            let title = match group.list.section {
                Section::Songs => self.tr("Songs", "曲"),
                Section::Albums => self.tr("Albums", "アルバム"),
                Section::Artists => self.tr("Artists", "アーティスト"),
                Section::Playlists => self.tr("Playlists", "プレイリスト"),
            };
            body = body.child(self.heading(title, 22.));
            let preview = group.list.section == Section::Songs && !state.all;
            for item in group.items.iter().take(if preview { 5 } else { 20 }) {
                index += 1;
                let line = row().id(("apple-hit", index)).py_2().gap_2().child(
                    col()
                        .min_w_0()
                        .flex_1()
                        .child(div().truncate().child(item.name.clone()))
                        .child(self.note(item.artist.clone())),
                );
                if let Some(list) = group.list.tracks(item) {
                    let title = item.name.clone();
                    let hover = self.color(2);
                    body = body.child(
                        line.cursor_pointer()
                            .rounded_lg()
                            .hover(move |d| d.bg(hover))
                            .child("›")
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.apple.library.shown = true;
                                s.apple.saved = false;
                                s.act(Intent::Go(Page::Apple), w);
                                s.open_apple_list(list.clone(), Some(title.clone()), cx);
                            })),
                    );
                } else if let Some(id) = &item.catalog_id {
                    let song = CatalogSong {
                        id: 0,
                        source: echovault_domain::SourceId::Catalog {
                            storefront: session.market.clone(),
                            song: id.clone(),
                        },
                        title: item.name.clone(),
                        artist: item.artist.clone(),
                        saved: false,
                    };
                    body = body.child(
                        line.child(self.note(item.album.clone()).flex_1().min_w_0())
                            .child(self.apple_actions(usize::MAX - index, &song, false, cx)),
                    );
                }
            }
            if preview && group.items.len() > 5 {
                body = body.child(
                    row()
                        .id("apple-all-hits")
                        .cursor_pointer()
                        .child(self.tr("See all songs", "すべての曲を見る"))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.apple.library.search.all = true;
                            cx.notify();
                        })),
                );
            }
        }
        Some(body)
    }
}
