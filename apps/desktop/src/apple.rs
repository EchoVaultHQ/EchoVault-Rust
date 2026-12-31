//! Signed-out discovery. Public charts do not create a subscriber session.
mod account;
use super::*;
use echovault_apple_music::charts::{Chart, Client, Failure, Item, Kind, Market};
use echovault_storage::catalog::CatalogSong;
use std::collections::BTreeMap;
#[derive(Clone, Copy)]
enum CatalogAction {
    Save,
    Next,
    Queue,
}

#[derive(Default)]
pub struct Discovery {
    library: account::Library,
    probe: bool,
    resumed: bool,
    web: Option<apple_web::SignIn>,
    parked: Option<apple_web::SignIn>,
    saved: bool,
    status: Option<apple_web::Status>,
    viewport: u32,
    market: Market,
    kind: Kind,
    chart: Option<Chart>,
    covers: BTreeMap<usize, Arc<RenderImage>>,
    selected: usize,
    failure: Option<Failure>,
    request: Option<Task<()>>,
    generation: u64,
}
impl Discovery {
    pub fn show_saved(&mut self) {
        self.saved = true;
        self.library.shown = false;
    }
}
fn artwork(client: &Client, item: &Item) -> Option<Arc<RenderImage>> {
    let data = client.thumbnail(item)?;
    decode_cover(data)
}
pub(super) fn decode_cover(data: Vec<u8>) -> Option<Arc<RenderImage>> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(data), image::ImageFormat::Jpeg);
    let mut limit = image::Limits::default();
    limit.max_image_width = Some(512);
    limit.max_image_height = Some(512);
    limit.max_alloc = Some(8 << 20);
    reader.limits(limit);
    let mut rgba = reader.decode().ok()?.into_rgba8();
    for p in rgba.pixels_mut() {
        p.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([image::Frame::new(rgba)])))
}
impl Shell {
    pub fn load_chart(&mut self, cx: &mut Context<Self>) {
        let apple = &mut self.apple;
        apple.request.take();
        apple.generation += 1;
        let generation = apple.generation;
        let (market, kind) = (apple.market, apple.kind);
        apple.chart = None;
        apple.failure = None;
        apple.selected = 0;
        for cover in std::mem::take(&mut apple.covers).into_values() {
            cx.drop_image(cover, None);
        }
        cx.notify();
        apple.request = Some(cx.spawn(async move |this, cx| {
            let client = Client::default();
            let http = client.clone();
            let result = cx
                .background_executor()
                .spawn(async move { http.fetch(market, kind) })
                .await;
            apple_web::wait_for_window(cx).await;
            let mut items = Vec::new();
            if this
                .update(cx, |s, cx| {
                    if s.apple.generation != generation {
                        return;
                    }
                    match result {
                        Ok(chart) => {
                            items = chart.items.clone();
                            s.apple.chart = Some(chart);
                        }
                        Err(error) => s.apple.failure = Some(error),
                    }
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
            // Bound in-flight work and publish the first row without waiting for the rest.
            for (batch, chunk) in items.chunks(4).enumerate() {
                let requests = chunk
                    .iter()
                    .cloned()
                    .map(|item| {
                        let client = client.clone();
                        cx.background_executor()
                            .spawn(async move { artwork(&client, &item) })
                    })
                    .collect::<Vec<_>>();
                for (n, job) in requests.into_iter().enumerate() {
                    let image = job.await;
                    apple_web::wait_for_window(cx).await;
                    if let Some(img) = image
                        && this
                            .update(cx, |s, cx| {
                                if s.apple.generation == generation {
                                    s.apple.covers.insert(batch * 4 + n, img);
                                    cx.notify();
                                }
                            })
                            .is_err()
                    {
                        return;
                    }
                }
            }
            let _ = this.update(cx, |s, cx| {
                if s.apple.generation == generation {
                    s.apple.request.take();
                    cx.notify();
                }
            });
        }));
    }
    pub fn catalog_tile(&self, source: &echovault_domain::SourceId, side: f32) -> Div {
        if let Some(cover) = self.youtube.covers.get(source) {
            return row()
                .flex_none()
                .size(px(side))
                .child(img(cover.clone()).size_full().rounded(px(side / 9.)));
        }
        let index = self.apple.chart.as_ref().and_then(|chart| {
            chart
                .items
                .iter()
                .position(|s| s.song().as_ref() == Some(source))
        });
        self.chart_cover(index.unwrap_or(usize::MAX), side)
    }
    fn chart_cover(&self, n: usize, side: f32) -> Div {
        let tile = row()
            .justify_center()
            .size(px(side))
            .flex_none()
            .rounded(px((side / 9.).min(16.)))
            .overflow_hidden()
            .bg(self.color(3));
        if let Some(cover) = self.apple.covers.get(&n) {
            tile.child(
                img(cover.clone())
                    .size_full()
                    .rounded(px((side / 9.).min(16.))),
            )
        } else {
            tile.child(
                svg()
                    .data(icons::MUSIC_2.as_bytes())
                    .text_color(self.color(5))
                    .size(px(side * 0.42)),
            )
        }
    }
    pub fn probe_apple_sdk(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.player.fixture);
        self.apple.web = self
            .player
            .index_path()
            .parent()
            .and_then(|root| apple_web::SignIn::open(w, root, None));
        if self.apple.web.is_none() {
            eprintln!("MusicKit adapter or WebView2 unavailable");
            cx.quit();
            return;
        }
        self.apple.probe = true;
        cx.notify();
    }
    pub fn preview_login(&mut self, check: bool, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.player.fixture);
        self.apple.probe = check;
        self.start_web_login(w, cx);
        if check && self.apple.web.is_none() {
            eprintln!("WebView2 unavailable");
            cx.quit();
        }
    }
    fn leave_sign_in(&mut self) {
        if let Some(web) = self.apple.web.take() {
            web.hide();
            if web.direct {
                self.apple.parked = Some(web);
            }
        }
        self.apple.status = None;
    }
    fn apple_overlay(&self) -> bool {
        self.menu.is_some()
            || self.tour.is_some()
            || self.controls.open.is_some()
            || self.nav.open.is_some()
            || self.editor.active
            || (self.layout.panel.is_some()
                && self.layout.tracks(self.apple.viewport).panel_column == 0)
    }
    pub fn apple_frame(&mut self, width: f32) {
        self.apple.viewport = width as u32;
        if let Some(web) = &self.apple.web {
            if self.page != Page::Apple || self.mini {
                self.leave_sign_in();
            } else if self.apple_overlay() {
                web.hide();
            }
        }
    }
    pub fn apple_tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(grant) = self.apple.web.as_ref().and_then(|w| w.take_grant()) {
            self.accept_grant(grant, cx);
            return;
        }
        let status = self.apple.web.as_ref().map(|w| w.status());
        if self.apple.probe {
            match status {
                Some(apple_web::Status::WebReady) if !self.apple.resumed => {
                    self.leave_sign_in();
                    cx.notify();
                    return;
                }
                None if self.apple.parked.is_some() => {
                    self.apple.resumed = true;
                    self.start_web_login(w, cx);
                    return;
                }
                Some(apple_web::Status::WebReady) => {
                    self.leave_sign_in();
                    if self
                        .apple
                        .parked
                        .as_ref()
                        .is_some_and(|web| web.direct && web.take_grant().is_none())
                    {
                        self.apple.parked = None;
                        super::SIGN_IN_CHECK_PASSED
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                        println!(
                            "PASS Apple login navigation, Back, resume and close in private WebView2. No native grant."
                        );
                    }
                    cx.quit();
                }
                Some(apple_web::Status::Checked) => {
                    super::SIGN_IN_CHECK_PASSED.store(true, std::sync::atomic::Ordering::Relaxed);
                    println!(
                        "PASS MusicKit SDK loaded by Rust WASM in WebView2 without credentials"
                    );
                    cx.quit();
                }
                None | Some(apple_web::Status::Failed | apple_web::Status::Blocked) => {
                    eprintln!("FAIL Apple sign-in page unavailable or navigation blocked");
                    cx.quit();
                }
                _ => {}
            }
        }
        if self.apple.web.as_ref().is_some_and(|web| web.direct)
            && matches!(
                status,
                Some(apple_web::Status::Blocked | apple_web::Status::Failed)
            )
        {
            self.apple.web.as_ref().unwrap().hide();
        }
        if self.apple.status != status {
            self.apple.status = status;
            cx.notify();
        }
    }
    pub fn apple_child(&self, cx: &mut Context<Self>) -> Option<Div> {
        use apple_web::Status;
        let web = self.apple.web.as_ref()?;
        let status = web.status();
        let label = match status {
            Status::Loading => self.tr("Loading Apple Music…", "Apple Music を読み込み中…"),
            Status::WebReady => self.tr(
                "Apple Music · Private web sign-in only",
                "Apple Music · プライベート Web サインイン",
            ),
            Status::Ready => self.tr(
                "Apple Music · Authorize library access",
                "Apple Music · ライブラリへのアクセスを許可",
            ),
            Status::Checked => "MusicKit SDK ready",
            Status::Denied => self.tr(
                "Authorization canceled or denied.",
                "認証がキャンセルまたは拒否されました。",
            ),
            Status::Blocked => self.tr(
                "Sign-in ended or redirected. EchoVault is still disconnected.",
                "別のウィンドウまたはページへの移動をブロックしました。",
            ),
            Status::Failed => self.tr(
                "Unable to load Apple Music.",
                "Apple Music を読み込めませんでした。",
            ),
        };
        let button = |id: &'static str| {
            row()
                .id(id)
                .cursor_pointer()
                .px_3()
                .py_1()
                .rounded_full()
                .bg(self.color(2))
        };
        let header = row()
            .gap_2()
            .px_3()
            .h(px(44.))
            .flex_none()
            .child(
                button("close-apple")
                    .child(self.tr("‹  Back", "‹  戻る"))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.leave_sign_in();
                        s.focus.focus(w, cx);

                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .child(label),
            )
            .child(
                button("reload-apple")
                    .child(self.tr("Reload", "再読み込み"))
                    .on_click(cx.listener(|s, _, _, cx| {
                        if let Some(web) = &s.apple.web {
                            web.reload();
                        }
                        cx.notify();
                    })),
            );
        let header = header.when(web.direct, |header| {
            header.child(
                button("close-web-session")
                    .child(self.tr("Close session", "セッションを閉じる"))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.leave_sign_in();
                        s.apple.parked = None;
                        s.focus.focus(w, cx);
                        cx.notify();
                    })),
            )
        });
        let page = col().size_full().child(header);
        if web.direct && matches!(status, Status::Blocked | Status::Failed) {
            return Some(page.child(div().p_6().child(self.note(self.tr(
                "Use Back to return to EchoVault, or Reload to open Apple sign-in again. Library access is separate.",
                "戻ると EchoVault に戻ります。再読み込みでサインイン画面を開きます。ライブラリは別途認証が必要です。"
            )))));
        }
        Some(page.when(!self.apple_overlay(), |c| c.child(web.surface())))
    }
    fn catalog_action(
        &mut self,
        song: &CatalogSong,
        action: CatalogAction,
        cx: &mut Context<Self>,
    ) {
        let saved = match action {
            CatalogAction::Save => Some(
                !self
                    .player
                    .catalog
                    .get(&song.source)
                    .is_some_and(|s| s.saved),
            ),
            _ => None,
        };
        match self
            .player
            .db
            .remember_catalog_song(&song.source, &song.title, &song.artist, saved)
        {
            Ok(record) => {
                self.player.error = None;
                if !matches!(action, CatalogAction::Save) {
                    let entry = self.player.catalog_entry(&record);
                    self.player.send(if matches!(action, CatalogAction::Next) {
                        Command::PlayNext(entry)
                    } else {
                        Command::Enqueue(entry)
                    });
                    if self.player.error.is_none() {
                        self.layout.panel = Some(Panel::Queue);
                    }
                }
                self.player.catalog.insert(record.source.clone(), record);
            }
            Err(_) => {
                self.player.error = Some(
                    self.tr(
                        "Could not store Apple Music metadata.",
                        "Apple Music の情報を保存できませんでした。",
                    )
                    .into(),
                )
            }
        }
        cx.notify();
    }
    fn apple_actions(
        &self,
        n: usize,
        song: &CatalogSong,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let saved = self
            .player
            .catalog
            .get(&song.source)
            .is_some_and(|s| s.saved);
        let mut buttons = row().gap_1().flex_wrap();
        for (action, key, label) in [
            (
                CatalogAction::Save,
                "apple-save",
                if saved {
                    self.tr("Remove", "削除")
                } else {
                    self.tr("Save", "保存")
                },
            ),
            (
                CatalogAction::Next,
                "apple-next",
                self.tr("Play next", "次に再生"),
            ),
            (
                CatalogAction::Queue,
                "apple-enqueue",
                if compact {
                    "+ "
                } else {
                    self.tr("Add to queue", "キューに追加")
                },
            ),
        ] {
            if compact && !matches!(action, CatalogAction::Queue) {
                continue;
            }
            let song = song.clone();
            buttons = buttons.child(
                row()
                    .id((key, n))
                    .cursor_pointer()
                    .justify_center()
                    .rounded_full()
                    .px_3()
                    .h(px(32.))
                    .text_size(px(if compact { 20. } else { 13. }))
                    .bg(self.color(2))
                    .text_color(self.color(4))
                    .hover(|d| d.bg(rgba(0x88888844)))
                    .child(label)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.catalog_action(&song, action, cx);
                    })),
            );
        }
        buttons
    }
    fn chart_link(&self, n: usize, item: &Item, primary: bool, cx: &mut Context<Self>) -> Div {
        if let Some(source) = item.song() {
            let song = CatalogSong {
                id: 0,
                source,
                title: item.title.clone(),
                artist: item.artist.clone(),
                saved: false,
            };
            self.apple_actions(n, &song, !primary, cx)
        } else if primary {
            self.note(self.tr(
                "Album chart · Track list requires catalog access",
                "アルバムチャート · 収録曲の表示にはカタログへのアクセスが必要です",
            ))
        } else {
            div()
        }
    }
    pub fn saved_apple_rows(&self, query: &str, cx: &mut Context<Self>) -> Option<Div> {
        let mut songs = self
            .player
            .catalog
            .values()
            .filter(|s| {
                s.saved
                    && (query.is_empty()
                        || s.title.to_lowercase().contains(query)
                        || s.artist.to_lowercase().contains(query))
            })
            .collect::<Vec<_>>();
        if songs.is_empty() {
            return None;
        }
        songs.sort_unstable_by_key(|s| std::cmp::Reverse(s.id));
        let mut list = col().flex_none().gap_2().child(self.heading(
            self.tr("Saved from Apple Music", "Apple Music から保存"),
            22.,
        ));
        for (n, song) in songs.into_iter().enumerate() {
            let echovault_domain::SourceId::Catalog { storefront, .. } = &song.source else {
                continue;
            };
            list = list.child(
                row()
                    .flex_wrap()
                    .gap_3()
                    .py_2()
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(128.))
                            .child(div().truncate().child(song.title.clone()))
                            .child(self.note(format!(
                                "{}  ·  {}",
                                song.artist,
                                storefront.to_uppercase()
                            ))),
                    )
                    .child(self.apple_actions(n, song, false, cx)),
            );
        }
        Some(list)
    }
    fn apple_nav(&self, cx: &mut Context<Self>) -> Div {
        let mut tabs = row().gap_2().flex_wrap();
        for (id, label) in [
            ("charts", self.tr("Charts", "チャート")),
            ("cloud", self.tr("Library", "ライブラリ")),
            ("saved", self.tr("Saved in EchoVault", "EchoVault に保存")),
        ] {
            let selected = match id {
                "cloud" => self.apple.library.shown,
                "saved" => self.apple.saved,
                _ => !self.apple.library.shown && !self.apple.saved,
            };
            tabs = tabs.child(
                row()
                    .id(id)
                    .cursor_pointer()
                    .px_3()
                    .py_2()
                    .rounded_full()
                    .bg(self.color(2))
                    .when(selected, |d| d.bg(self.color(4)).text_color(self.color(0)))
                    .child(label)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.apple.library.shown = id == "cloud";
                        s.apple.saved = id == "saved";
                        if id == "charts" && s.apple.generation == 0 {
                            s.load_chart(cx);
                        }
                        cx.notify();
                    })),
            );
        }
        tabs.child(div().flex_1()).child(self.sign_in_button(cx))
    }
    pub fn apple_page(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let state = &self.apple;
        if state.library.shown {
            return self.account_page(cx);
        }
        if state.saved {
            return col()
                .gap_4()
                .child(self.heading("Apple Music", 40.))
                .child(self.apple_nav(cx))
                .child(self.note(self.tr(
                    "Saved on this device. Open Library for your Apple Music account.",
                    "この端末に保存されます。Apple Music の曲はライブラリで確認できます。",
                )))
                .child(self.saved_apple_rows("", cx).unwrap_or_else(|| {
                    self.note(self.tr(
                        "Save a song from Charts to see it here.",
                        "チャートから曲を保存するとここに表示されます。",
                    ))
                }));
        }
        if state.generation == 0 {
            return self.apple_unavailable(cx);
        }
        let mut controls = row().gap_1().rounded_full().bg(self.color(2)).p_1();
        for (i, (label, market)) in [("US", Market::Us), ("IN", Market::In), ("JP", Market::Jp)]
            .into_iter()
            .enumerate()
        {
            controls = controls.child(
                row()
                    .id(("market", i))
                    .px_3()
                    .h(px(31.))
                    .cursor_pointer()
                    .rounded_full()
                    .text_size(px(13.))
                    .when(market == state.market, |d| {
                        d.bg(self.color(4)).text_color(self.color(0))
                    })
                    .child(label)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if s.apple.market != market {
                            s.apple.market = market;
                            s.load_chart(cx);
                        }
                    })),
            );
        }
        let mut tabs = row().gap_1().p_1().bg(self.color(2)).rounded_full();
        for (i, (label, kind)) in [
            (self.tr("Songs", "曲"), Kind::Songs),
            (self.tr("Albums", "アルバム"), Kind::Albums),
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                row()
                    .id(("chart-type", i))
                    .px_3()
                    .h(px(31.))
                    .rounded_full()
                    .cursor_pointer()
                    .when(state.kind == kind, |d| {
                        d.bg(self.color(4)).text_color(self.color(0))
                    })
                    .child(label)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if s.apple.kind != kind {
                            s.apple.kind = kind;
                            s.load_chart(cx);
                        }
                    })),
            );
        }
        let mut page = col()
            .gap_4()
            .w_full()
            .child(
                row()
                    .flex_wrap()
                    .gap_3()
                    .child(self.heading("Apple Music", if width < 730. { 34. } else { 46. }))
                    .child(div().flex_1())
                    .child(controls)
                    .child(tabs)
                    .child(
                        row()
                            .id("refresh-apple")
                            .cursor_pointer()
                            .justify_center()
                            .size(px(36.))
                            .rounded_full()
                            .bg(self.color(2))
                            .text_size(px(21.))
                            .child("↻")
                            .on_click(cx.listener(|s, _, _, cx| {
                                if s.apple.request.is_none() {
                                    s.load_chart(cx);
                                }
                            })),
                    ),
            )
            .child(self.apple_nav(cx))
            .child(self.note(self.tr(
                "Save and queue songs locally. Protected playback is unavailable.",
                "曲をローカルに保存し、キューに追加できます。保護された音源の再生は未対応です。",
            )));
        if let Some(error) = &state.failure {
            let message = match error {
                Failure::RateLimited => self.tr(
                    "Apple Music is rate limiting requests. Try again later.",
                    "時間をおいてから再試行してください。",
                ),
                Failure::Invalid => self.tr(
                    "The chart response was not usable.",
                    "チャートのデータが無効です。",
                ),
                Failure::Unavailable => self.tr(
                    "Could not reach the Apple Music charts.",
                    "Apple Music のチャートに接続できません。",
                ),
            };
            return page.child(self.note(message)).child(
                row()
                    .id("apple-retry")
                    .cursor_pointer()
                    .child(self.tr("Try again", "再試行"))
                    .on_click(cx.listener(|s, _, _, cx| s.load_chart(cx))),
            );
        }
        let Some(chart) = &state.chart else {
            return page
                .child(self.note(self.tr("Loading Apple Music charts…", "チャートを読み込み中…")));
        };
        let selected = state.selected;
        let item = &chart.items[selected];
        let tint = state
            .covers
            .get(&selected)
            .and_then(|art| art.as_bytes(0))
            .and_then(browse::vibrant)
            .unwrap_or(rgb(0x494645));
        let tint = Rgba {
            r: tint.r * 0.48,
            g: tint.g * 0.48,
            b: tint.b * 0.48,
            a: 1.,
        };
        let meta = [item.genre.as_str(), item.released.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("  ·  ");
        let info = col()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(self.heading(item.title.clone(), if width > 740. { 32. } else { 24. }))
            .child(
                div()
                    .truncate()
                    .text_size(px(17.))
                    .child(item.artist.clone()),
            )
            .child(self.note(meta).text_color(rgba(0xffffffbf)))
            .child(row().mt_1().child(self.chart_link(25, item, true, cx)));
        page = page.child(
            row()
                .gap_5()
                .rounded(px(18.))
                .p_5()
                .bg(tint)
                .text_color(rgb(0xffffff))
                .child(self.chart_cover(selected, if width > 740. { 150. } else { 110. }))
                .child(info),
        );
        page = page.child(
            row()
                .justify_between()
                .gap_3()
                .child(self.heading(
                    match state.kind {
                        Kind::Songs => self.tr("Top Songs", "トップソング"),
                        Kind::Albums => self.tr("Top Albums", "トップアルバム"),
                    },
                    24.,
                ))
                .child(self.note(chart.updated.clone())),
        );
        let columns = if width >= 900. {
            3
        } else if width >= 600. {
            2
        } else {
            1
        };
        let mut list = col().gap_1();
        for start in (0..chart.items.len()).step_by(columns) {
            let mut line = row().gap_4();
            for n in start..start + columns {
                let Some(item) = chart.items.get(n) else {
                    line = line.child(div().flex_1());
                    continue;
                };
                let select = row()
                    .id(("chart-item", n))
                    .cursor_pointer()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .h(px(62.))
                    .child(self.note((n + 1).to_string()).w(px(22.)).text_center())
                    .child(self.chart_cover(n, 46.))
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .gap_1()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(item.title.clone()),
                            )
                            .child(self.note(item.artist.clone())),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.apple.selected = n;
                        cx.notify();
                    }));
                line = line.child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .rounded_lg()
                        .when(selected == n, |d| d.bg(self.color(2)))
                        .child(select)
                        .child(self.chart_link(n, item, false, cx)),
                );
            }
            list = list.child(line);
        }
        page.child(list)
    }
}

pub fn inspect(frame: u32, w: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(w,move|s,w,cx|{
        if s.page!=Page::Apple{return;}
        if s.apple.request.is_some() && frame<3600{

            inspect(frame+1,w,cx);
            return;
        }
        if frame<2{cx.notify();inspect(frame+1,w,cx);return;}
        cx.on_next_frame(w,|s,w,cx|{
            if s.page!=Page::Apple{return;}
            capture(w,"apple-live");
            println!("Apple Music inspection: {} public entries, {} covers. Subscriber transport unsupported.",s.apple.chart.as_ref().map_or(0,|c|c.items.len()),s.apple.covers.len());
            cx.notify();
        });
        cx.notify();
    });
}
