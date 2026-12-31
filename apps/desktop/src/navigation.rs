use super::*;
use icons::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Drawer {
    Sources,
    Lists,
}
#[derive(Default)]
pub struct Nav {
    pub open: Option<Drawer>,
    pub filter: field::Editor,
    creating: bool,
}
impl Shell {
    pub fn toggle_nav(&mut self, d: Drawer) {
        self.finish_input();
        self.nav.open = if self.nav.open == Some(d) {
            None
        } else {
            Some(d)
        };
        self.nav.filter = Default::default();
        self.nav.creating = false;
        if self.nav.open == Some(Drawer::Lists) {
            self.home_data.reload(&self.player);
        }
    }
    pub fn create_playlist(&mut self) {
        self.focus_input(Target::List);
        self.nav.creating = true;
        self.editor.set(String::new());
    }
    fn matches_list(&self) -> Vec<usize> {
        let q = if self.input == Target::List {
            &self.editor.text
        } else {
            &self.nav.filter.text
        };
        let q = q.trim().to_lowercase();
        (0..=self.home_data.lists.len())
            .filter(|&n| self.nav.creating || self.playlist_link(n).1.to_lowercase().contains(&q))
            .collect()
    }
    pub fn submit_list(&mut self, enter: bool, w: &mut Window) {
        let name = self.editor.text.trim().to_owned();
        if self.nav.creating && enter && name.is_empty() {
            return;
        }
        self.finish_input();
        if !enter {
            if self.nav.creating {
                self.nav.creating = false;
                self.nav.filter = Default::default();
            } else {
                self.nav.open = None;
            }
        } else if self.nav.creating {
            match self.player.db.create_list(&name) {
                Ok(id) => {
                    self.home_data.reload(&self.player);
                    self.act(Intent::Go(Page::Playlist(id)), w);
                }
                Err(_) => self.player.error = Some("Could not create playlist".into()),
            }
        } else if let Some(&n) = self.matches_list().first() {
            self.act(self.playlist_link(n).0, w);
        }
    }
    pub fn rail(&self, height: f32, cx: &mut Context<Self>) -> Div {
        use Page::*;
        let side = if height <= 800. { 36. } else { 44. };
        let mut links = col()
            .id("nav")
            .py_2()
            .gap_1()
            .items_center()
            .size_full()
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let divider = || {
            div()
                .my_1()
                .w(px(28.))
                .h(px(1.))
                .flex_none()
                .bg(self.color(3))
        };
        for (id, page, icon) in [
            ("home", Home, HOUSE),
            ("songs", Songs, MUSIC),
            ("library", Library, LIBRARY),
            ("artists", Artists, USER),
            ("map", Map, GLOBE),
            ("stats", Stats, CHART_PIE),
            ("enhance", Enhance, SPARKLES),
        ] {
            if page == Enhance {
                links = links.child(divider());
            }
            let selected = self.page == page
                || matches!(
                    (page, self.page),
                    (Library, Album(_)) | (Artists, Artist(_))
                );
            links = links.child(
                self.icon(id, icon, Intent::Go(page), cx)
                    .size(px(side))
                    .when(selected, |d| d.bg(self.color(3))),
            );
        }
        links = links.child(divider());
        for (id, icon, d) in [
            ("sources", CABLE, Drawer::Sources),
            ("lists", LIST_MUSIC, Drawer::Lists),
        ] {
            links = links.child(
                self.icon(id, icon, Intent::Drawer(d), cx)
                    .size(px(side))
                    .when(self.nav.open == Some(d), |d| d.bg(self.color(3))),
            );
        }
        self.card()
            .w(px(64.))
            .rounded(px(32.))
            .overflow_hidden()
            .flex_none()
            .child(links)
    }
    fn nav_link(
        &self,
        n: usize,
        icon: &'static str,
        name: String,
        meta: String,
        a: Intent,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.button(("nav-row", n), a, cx)
            .justify_start()
            .gap_3()
            .h(px(54.))
            .px_2()
            .flex_none()
            .rounded_lg()
            .child(
                row()
                    .size(px(36.))
                    .rounded_lg()
                    .justify_center()
                    .bg(if icon == HEART {
                        self.color(7)
                    } else {
                        self.color(2)
                    })
                    .child(
                        svg()
                            .data(icon.as_bytes())
                            .size(px(18.))
                            .text_color(self.color(4)),
                    ),
            )
            .child(
                col()
                    .min_w_0()
                    .child(div().truncate().child(name))
                    .child(self.note(meta)),
            )
    }
    pub fn nav_panel(&self, cx: &mut Context<Self>) -> Option<Div> {
        let d = self.nav.open?;
        let mut body = self
            .card()
            .absolute()
            .bottom_0()
            .left(px(80.))
            .w(px(290.))
            .max_h(px(460.))
            .p_3()
            .gap_2()
            .shadow_lg()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.finish_input();
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        if d == Drawer::Sources {
            body = body
                .child(self.heading(self.tr("Sources", "ソース"), 22.))
                .child(self.nav_link(
                    0,
                    HARD_DRIVE,
                    self.tr("Local files", "ローカルファイル").into(),
                    self.count_label(self.player.songs.len()),
                    Intent::Go(Page::Songs),
                    cx,
                ))
                .child(self.nav_link(
                    2,
                    MUSIC_2,
                    "YouTube Music".into(),
                    self.tr("Your library", "ライブラリ").into(),
                    Intent::Go(Page::Youtube),
                    cx,
                ))
                .child(self.nav_link(
                    1,
                    MUSIC_2,
                    "Apple Music".into(),
                    self.apple_connection_label().into(),
                    Intent::Go(Page::Apple),
                    cx,
                ))
                .child(
                    self.button("manage", Intent::Tab(3), cx)
                        .h(px(36.))
                        .child(self.tr("Manage sources", "ソースを管理")),
                );
        } else {
            let mut lists = col().id("pop-lists").overflow_y_scroll().max_h(px(290.));
            for n in self.matches_list() {
                let (action, name, count) = self.playlist_link(n);
                lists = lists.child(self.nav_link(
                    n,
                    if n == 0 { HEART } else { LIST_MUSIC },
                    name,
                    count,
                    action,
                    cx,
                ));
            }
            body = body
                .child(
                    row()
                        .justify_between()
                        .child(self.heading(self.tr("Playlists", "プレイリスト"), 22.))
                        .child(
                            self.button("see-all", Intent::Go(Page::Playlists), cx)
                                .child(self.note(self.tr("See all", "すべて表示"))),
                        ),
                )
                .child(
                    row()
                        .bg(self.color(2))
                        .gap_2()
                        .h(px(36.))
                        .px_3()
                        .rounded_full()
                        .child(
                            svg()
                                .size(px(15.))
                                .data(if self.nav.creating { PLUS } else { SEARCH }.as_bytes())
                                .text_color(self.color(5)),
                        )
                        .child(self.field(
                            Target::List,
                            if self.nav.creating {
                                self.tr("Playlist name", "プレイリスト名")
                            } else {
                                self.tr("Search playlists", "プレイリストを検索")
                            },
                            cx,
                        )),
                )
                .child(lists)
                .when(!self.nav.creating, |b| {
                    b.child(
                        self.button("new", Intent::CreateList, cx)
                            .gap_2()
                            .h(px(36.))
                            .child(
                                svg()
                                    .size(px(16.))
                                    .data(PLUS.as_bytes())
                                    .text_color(self.color(4)),
                            )
                            .child(self.tr("New playlist", "新規プレイリスト")),
                    )
                })
                .when(self.nav.creating, |b| {
                    b.child(
                        row()
                            .id("create")
                            .justify_center()
                            .h(px(36.))
                            .cursor_pointer()
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.focus_input(Target::List);
                                s.submit_list(true, w);
                                cx.notify();
                            }))
                            .child(self.tr("Create", "作成")),
                    )
                });
        }
        Some(body)
    }
}
pub fn verify(stage: u8, frame: u8, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window,move|s,w,cx|{
        if frame<3{cx.notify();verify(stage,frame+1,w,cx);return;}
        match stage{
            0=>{assert_eq!(s.insights.albums,12);assert_eq!(s.insights.artists,6);capture(w,"stats");s.act(Intent::Go(Page::Map),w);}
            1=>{capture(w,"map");s.act(Intent::Drawer(Drawer::Sources),w);}
            2=>{capture(w,"sources");w.resize(size(px(790.),px(630.)));s.act(Intent::Drawer(Drawer::Lists),w);}
            3=>{capture(w,"playlist-panel");s.act(Intent::CreateList,w);s.replace_text_in_range(None,"  夜景  ",w,cx);s.submit_list(true,w);}
            4=>{assert!(matches!(s.page,Page::Playlist(_)));s.act(Intent::Drawer(Drawer::Lists),w);s.focus_input(Target::List);s.replace_text_in_range(None,"夜",w,cx);assert_eq!(s.matches_list().len(),1);s.submit_list(true,w);}
            5=>{assert_eq!(s.player.db.playlists().unwrap()[0].name,"夜景");println!("PASS Stats, Map, compact navigation, source links, playlist creation and filtering");cx.notify();countries::verify(0,0,w,cx);return;}
            _=>unreachable!()
        }
        cx.notify();verify(stage+1,0,w,cx);
    });
}
