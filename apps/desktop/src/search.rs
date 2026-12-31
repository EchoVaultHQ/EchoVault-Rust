use super::*;
use icons::*;
pub(super) type Item = (&'static str, &'static str, Option<Intent>);
impl Shell {
    fn commands(&self) -> Vec<Item> {
        use Intent::*;
        use Page::*;
        if self.editor.text.is_empty() {
            return vec![(self.tr("Commands", "コマンド"), CHEVRON_RIGHT, None)];
        }
        let cmd = self.editor.text.strip_prefix('>');
        let q = cmd.unwrap_or(&self.editor.text).trim().to_lowercase();
        let mut items = Vec::new();
        for (setting, en, ja, icon, action) in [
            (false, "Go to Home", "ホームへ移動", HOUSE, Go(Home)),
            (
                false,
                "Go to All Songs",
                "すべての曲へ移動",
                MUSIC,
                Go(Songs),
            ),
            (
                false,
                "Go to Artists",
                "アーティストへ移動",
                USER,
                Go(Artists),
            ),
            (
                false,
                "Go to Albums",
                "アルバムへ移動",
                LIBRARY,
                Go(Library),
            ),
            (
                false,
                "Go to Playlists",
                "プレイリストへ移動",
                LIST_MUSIC,
                Go(Playlists),
            ),
            (
                false,
                "Open Enhance Studio",
                "高音質化スタジオを開く",
                SPARKLES,
                Go(Enhance),
            ),
            (false, "Open Settings", "設定を開く", SETTINGS, Go(Settings)),
            (false, "Toggle theme", "テーマを切り替え", SUN, Theme),
            (
                false,
                "Toggle now playing",
                "再生中を切り替え",
                MUSIC_2,
                Panel(echovault_desktop::Panel::NowPlaying),
            ),
            (
                false,
                "Toggle queue",
                "キューを切り替え",
                LIST_MUSIC,
                Panel(echovault_desktop::Panel::Queue),
            ),
            (
                false,
                "Toggle lyrics",
                "歌詞を切り替え",
                CAPTIONS,
                Panel(echovault_desktop::Panel::Lyrics),
            ),
            (true, "Profile", "プロフィール", USER, Go(Profile)),
            (
                true,
                "Media folders",
                "メディアフォルダ",
                FOLDER_COG,
                Go(Media),
            ),
        ] {
            let label = self.tr(en, ja);
            if (setting || cmd.is_some()) && label.to_lowercase().contains(&q) {
                items.push((label, icon, Some(action)));
            }
        }
        self.setting_commands(&q, &mut items);
        items
    }
    fn palette(&self) -> bool {
        self.editor.text.is_empty()
            || self.editor.text.starts_with('>')
            || matches!(self.page, Page::Settings | Page::Profile)
    }
    pub(super) fn edited(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.input != Target::Search {
            w.notify_text_input_changed(&self.focus);
            cx.notify();
            return;
        }
        self.command_index = 0;
        self.command_scroll.scroll_to_item(0);
        if !self.palette() {
            self.query = self.editor.text.trim().to_owned();
            if self.page != Page::Search {
                self.act(Intent::Go(Page::Search), w);
                self.editor.active = true;
            }
            self.request_search(false, cx);
            if !self.editor.composing() {
                self.search_youtube(cx);
                self.search_apple(cx);
            }
        } else if self.page == Page::Search && self.editor.text.is_empty() {
            self.query.clear();
            self.request_search(false, cx);
            self.search_youtube(cx);
            self.search_apple(cx);
        }
        w.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn run_command(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(&(_, _, action)) = self.commands().get(index) {
            if let Some(action) = action {
                self.editor.set(String::new());
                self.editor.blur();
                self.act(action, w);
            } else {
                self.editor.set(">".into());
                self.edited(w, cx);
            }
            cx.notify();
        }
    }
    pub(super) fn search_key(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.composing() {
            return;
        }
        if self.input == Target::List && matches!(k.key.as_str(), "enter" | "escape") {
            self.submit_list(k.key == "enter", w);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.input != Target::Search {
            match k.key.as_str() {
                "enter" | "escape" => {
                    self.finish_input();
                    cx.stop_propagation();
                    cx.notify();
                }
                _ => self.edit_key(k, w, cx),
            }
            return;
        }
        match k.key.as_str() {
            "escape" => self.editor.blur(),
            "enter" if self.palette() => self.run_command(self.command_index, w, cx),
            "enter" => {
                self.edited(w, cx);
                self.editor.blur();
            }
            "down" | "up" if self.palette() => {
                let n = self.commands().len().max(1);
                self.command_index =
                    (self.command_index + if k.key == "down" { 1 } else { n - 1 }) % n;
                self.command_scroll.scroll_to_item(self.command_index);
            }
            _ => return self.edit_key(k, w, cx),
        }
        cx.stop_propagation();
        cx.notify();
    }
    pub(super) fn command_popup(&self, width: f32, cx: &mut Context<Self>) -> Option<Div> {
        if self.input != Target::Search
            || !self.editor.active
            || !self.palette()
            || self.editor.composing()
        {
            return None;
        }
        let items = self.commands();
        // Match the inset top row with two buttons before search and three after it.
        let size = ((width - 32.) * 0.42).min(520.);
        let mut list = col()
            .id("commands")
            .track_scroll(&self.command_scroll)
            .overflow_y_scroll()
            .max_h(px(352.))
            .p_1()
            .gap_1()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if items.is_empty() {
            list = list
                .child(self.note(self.tr("No matching commands", "一致するコマンドがありません")));
        }
        for (i, (label, icon, _)) in items.into_iter().enumerate() {
            list = list.child(
                row()
                    .id(("cmd", i))
                    .cursor_pointer()
                    .h(px(36.))
                    .flex_none()
                    .rounded_md()
                    .gap_3()
                    .px_3()
                    .when(self.command_index == i, |d| d.bg(self.color(3)))
                    .hover(|d| d.bg(self.color(3)))
                    .on_click(cx.listener(move |s, _, w, cx| s.run_command(i, w, cx)))
                    .child(
                        svg()
                            .data(icon.as_bytes())
                            .text_color(self.color(5))
                            .size(px(16.)),
                    )
                    .child(label),
            );
        }
        Some(
            div()
                .absolute()
                .top_0()
                .left(px((width - size) / 2. - 20.))
                .w(px(size))
                .rounded_xl()
                .border_1()
                .border_color(self.color(3))
                .bg(self.color(1))
                .shadow_lg()
                .occlude()
                .child(list),
        )
    }
    pub(super) fn search_page(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let q = self.query.to_lowercase();
        let mut body = col()
            .id("search-results")
            .size_full()
            .overflow_y_scroll()
            .p_6()
            .gap_4();
        if q.is_empty() {
            return div().size_full().child(body.child(self.note(self.tr(
                "Start typing to search your library",
                "入力してライブラリを検索",
            ))));
        }
        body = body.child(self.heading(
            format!("{} “{}”", self.tr("Results for", "検索結果"), self.query),
            32.,
        ));
        if self.searching {
            return div()
                .size_full()
                .child(body.child(self.note(self.tr("Searching…", "検索中…"))));
        }
        let artists = self.search_artists(&q);
        let playlists = self
            .player
            .db
            .playlists()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.name.to_lowercase().contains(&q))
            .take(6)
            .collect::<Vec<_>>();
        let apple = self.saved_apple_rows(&q, cx);
        let catalog = self.apple_results(cx);
        let youtube = self.youtube_results(cx);
        if self.matches.is_empty()
            && artists.is_empty()
            && playlists.is_empty()
            && apple.is_none()
            && catalog.is_none()
            && youtube.is_none()
        {
            return div()
                .size_full()
                .child(body.child(self.note(self.tr("No results found", "見つかりませんでした"))));
        }
        body = body.children(apple);
        if !self.matches.is_empty() || !artists.is_empty() || !playlists.is_empty() {
            body = body.child(self.note(self.tr("In your library", "ライブラリ内")));
        }
        if !self.matches.is_empty() {
            body = body.child(
                row()
                    .justify_between()
                    .child(self.heading(self.tr("Songs", "曲"), 22.))
                    .when(self.matches.len() > 8, |d| {
                        d.child(
                            row()
                                .id("all-matches")
                                .cursor_pointer()
                                .child(self.tr("See all songs", "すべての曲を見る"))
                                .on_click(cx.listener(|s, _, _, cx| s.request_search(true, cx))),
                        )
                    }),
            );
            let mut rows = col().flex_none();
            for (n, &i) in self.matches.iter().take(8).enumerate() {
                rows = rows.child(self.track(i, n, width, cx));
            }
            body = body.child(rows);
        }
        body = body.children(catalog).children(youtube);
        if !artists.is_empty() {
            body = body.child(self.heading(self.tr("Artists", "アーティスト"), 22.));
            let mut tiles = row().gap_4().flex_wrap().flex_none();
            for i in artists {
                tiles = tiles.child(
                    self.button(("found-artist", i), Intent::Go(Page::Artist(i)), cx)
                        .flex_col()
                        .w(px(138.))
                        .gap_2()
                        .p_2()
                        .child(
                            div()
                                .size(px(120.))
                                .rounded_full()
                                .overflow_hidden()
                                .child(self.cover(i, 120.)),
                        )
                        .child(self.player.songs[i].artist.clone()),
                );
            }
            body = body.child(tiles);
        }
        let mut seen = std::collections::HashSet::new();
        let albums = self
            .matches
            .iter()
            .copied()
            .filter(|&i| {
                let name = &self.player.songs[i].album;
                !name.is_empty() && name.to_lowercase().contains(&q) && seen.insert(name)
            })
            .collect::<Vec<_>>();
        if !albums.is_empty() {
            body = body.child(self.heading(self.tr("Albums", "アルバム"), 22.));
            let mut tiles = row().gap_4().flex_wrap().flex_none();
            for i in albums {
                let song = &self.player.songs[i];
                tiles = tiles.child(
                    self.button(("found-album", i), Intent::Go(Page::Album(i)), cx)
                        .flex_col()
                        .w(px(138.))
                        .gap_2()
                        .p_2()
                        .child(self.cover(i, 120.))
                        .child(div().w_full().truncate().child(song.album.clone()))
                        .child(self.note(song.artist.clone())),
                );
            }
            body = body.child(tiles);
        }
        if !playlists.is_empty() {
            body = body.child(self.heading(self.tr("Playlists", "プレイリスト"), 22.));
            for p in playlists {
                body = body.child(
                    self.button(
                        ("found-playlist", p.id as usize),
                        Intent::Go(Page::Playlist(p.id)),
                        cx,
                    )
                    .gap_3()
                    .p_2()
                    .child(
                        svg()
                            .data(LIST_MUSIC.as_bytes())
                            .text_color(self.color(5))
                            .size(px(22.)),
                    )
                    .child(p.name),
                );
            }
        }
        div().size_full().child(body)
    }
}

pub(super) fn verify(stage: u8, frame: u32, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window,move|s,w,cx|{
    assert!(frame<600,"search stage {stage}");
    let mut next=stage;
    if frame>=3 {
        let keys=|w:&Window,ks:&'static [&'static str],cx:&mut Context<Shell>|w.defer(cx,move|w,cx|{
           for k in ks{w.dispatch_keystroke(Keystroke::parse(k).unwrap(),cx);}
        });
        match stage{
            0=>{keys(w,&["ctrl-k"],cx);next+=1;}
            1=>{assert!(s.editor.active);assert_eq!(s.commands().len(),1);keys(w,&["enter"],cx);next+=1;}
            2=>{assert_eq!(s.editor.text,">");capture(w,"commands");keys(w,&["up","down","a","l","b"],cx);next+=1;}
            3=>{assert_eq!(s.commands().len(),1);keys(w,&["enter"],cx);next+=1;}
            4=>{assert_eq!(s.page,Page::Library);keys(w,&["ctrl-k"],cx);next+=1;}
            5=>{keys(w,&["h","a","r","u"],cx);next+=1;}
            6 if !s.searching=>{assert_eq!(s.page,Page::Search);assert_eq!(s.matches.len(),2);assert_eq!(s.search_artists("haru").len(),1);next+=1;}
            7=>{capture(w,"search");keys(w,&["escape"],cx);next+=1;}
            8=>{assert!(!s.editor.active);println!("PASS native Ctrl+K, command selection, IME text dispatch, artist and track results, Escape");s.act(Intent::Go(Page::Apple),w);cx.notify();settings::verify(0,0,w,cx);return;}
            _=>{}
        }
    }
    cx.notify();verify(next,if stage==next{frame+1}else{0},w,cx);
 });
}
