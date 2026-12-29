use super::*;
use controls::Popup;
use echovault_core::{Queue, Repeat};
use icons::*;

#[derive(Default)]
pub struct Mini {
    pub panel: Option<Panel>,
    restore: Option<Size<Pixels>>,
    backdrop: Option<(usize, Arc<RenderImage>)>,
}

impl Shell {
    pub fn toggle_mini(&mut self, w: &mut Window) {
        self.compact.panel = None;
        self.mini = !self.mini;
        if self.mini {
            self.compact.restore = Some(w.viewport_size());
            w.resize(size(px(350.), px(160.)));
        } else if let Some(original) = self.compact.restore.take() {
            w.resize(original);
        }
    }
    pub fn expand_mini(&mut self, p: Panel, w: &mut Window) {
        if self.mini {
            self.compact.panel = (self.compact.panel != Some(p)).then_some(p);
            w.resize(size(
                px(350.),
                px(if self.compact.panel.is_some() {
                    500.
                } else {
                    160.
                }),
            ));
        }
    }
    pub fn update_backdrop(&mut self, cx: &mut Context<Self>) {
        let current = self.player.current();
        if self.compact.backdrop.as_ref().map(|b| b.0) == current {
            return;
        }
        if let Some((_, previous)) = self.compact.backdrop.take() {
            cx.drop_image(previous, None);
        }
        let Some(i) = current else {
            return;
        };
        let art = self.artwork(i);
        let size = art.size(0);
        let (w, h) = (usize::from(size.width), usize::from(size.height));
        let Some(data) = art.as_bytes(0) else {
            return;
        };
        if w == 0 || h == 0 {
            return;
        }
        // Sample the center crop once per track, then blur at thumbnail resolution.
        let mut tiny = image::RgbaImage::from_fn(56, 32, |x, y| {
            let u = x as usize * w / 56;
            let v = h / 4 + y as usize * h / 64;
            let offset = (v * w + u) * 4;
            image::Rgba([data[offset], data[offset + 1], data[offset + 2], 255])
        });
        for pixel in tiny.pixels_mut() {
            for c in &mut pixel.0[..3] {
                *c = (*c as f32 * 0.4) as u8;
            }
        }
        let image = image::imageops::blur(&tiny, 4.);
        self.compact.backdrop = Some((i, Arc::new(RenderImage::new([image::Frame::new(image)]))));
    }
    fn queue_row(&self, q: &Queue, index: usize, preview: bool, cx: &mut Context<Self>) -> Div {
        let entry = if preview {
            q.entries().get(index)
        } else {
            q.displayed(index)
        };
        let Some(entry) = entry else {
            return div();
        };
        let (title, artist, length, cover) = match &entry.source {
            echovault_domain::SourceId::Local { content } => {
                let Some(i) = self
                    .player
                    .songs
                    .iter()
                    .position(|s| s.id as u64 == *content)
                else {
                    return self.note(self.tr("Local track unavailable", "ローカル曲なし"));
                };
                let song = &self.player.songs[i];
                let seconds = song.duration as u64;
                (
                    song.title.clone(),
                    self.byline(i),
                    format!("{}:{:02}", seconds / 60, seconds % 60),
                    self.cover(i, 40.).into_any_element(),
                )
            }
            source => {
                let item = self.player.catalog.get(source);
                (
                    item.map_or_else(|| "Apple Music".to_string(), |s| s.title.clone()),
                    item.map_or_else(
                        || self.tr("Unavailable", "利用できません").to_owned(),
                        |s| format!("{} · Apple Music", s.artist),
                    ),
                    "—".into(),
                    self.apple_tile(source, 40.).into_any_element(),
                )
            }
        };
        let selected = q
            .selected()
            .is_some_and(|e| e.occurrence == entry.occurrence);
        let mut link = self
            .button(("queued", index), Intent::Select(entry.occurrence), cx)
            .justify_start()
            .gap_2()
            .h(px(52.))
            .flex_1()
            .min_w_0()
            .rounded_lg()
            .px_1();
        if !preview {
            link = link.child(
                self.note(if selected {
                    "♫".into()
                } else {
                    (index + 1).to_string()
                })
                .w(px(23.))
                .text_center(),
            );
        }
        link = link.child(cover).child(
            col()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(title))
                .child(self.note(artist)),
        );
        if !preview {
            link = link.child(self.note(length));
        }
        row()
            .w_full()
            .h(px(56.))
            .flex_none()
            .rounded_lg()
            .when(selected && !preview, |d| d.bg(self.color(2)))
            .child(link)
            .when(!preview, |d| {
                d.child(
                    self.button(("remove", index), Intent::Remove(entry.occurrence), cx)
                        .size(px(26.))
                        .child(
                            svg()
                                .size(px(14.))
                                .text_color(self.color(5))
                                .data(X.as_bytes()),
                        ),
                )
            })
    }
    fn queue_list(&self, cx: &mut Context<Self>) -> Div {
        let q = self.player.view.latest().queue.clone();
        let count = q.entries().len();
        let mut pane = col().size_full().min_h_0().gap_2().px_3().pb_2();
        let head = row()
            .gap_2()
            .child(self.heading(self.tr("Play Queue", "再生キュー"), 20.))
            .child(self.note(format!("/ {count}")))
            .when(q.shuffled(), |d| {
                d.child(self.note(self.tr("Shuffled", "シャッフル")))
            });
        pane = pane.child(head);
        if count == 0 {
            return pane.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        svg()
                            .size(px(22.))
                            .data(LIST_MUSIC.as_bytes())
                            .text_color(self.color(5)),
                    )
                    .child(self.note(self.tr("Queue is empty", "キューは空です"))),
            );
        }
        pane.child(
            uniform_list(
                "queue-list",
                count,
                cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|n| s.queue_row(&q, n, false, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0()
            .w_full(),
        )
    }
    fn now_playing(&self, cx: &mut Context<Self>) -> Div {
        let mut body = col().gap_3().p_4().flex_none();
        if let Some(i) = self.player.current() {
            let s = &self.player.songs[i];
            body = body
                .child(self.cover(i, 346.))
                .child(self.heading(s.title.clone(), 30.))
                .child(self.note(self.byline(i)))
                .child(
                    row().gap_2().child(self.note(self.chip(i))).child(
                        self.button("signal-chip", Intent::Popup(Popup::Signal), cx)
                            .px_3()
                            .py_1()
                            .bg(self.color(2))
                            .child(self.tr("Signal path", "信号経路")),
                    ),
                );
        } else if let Some(song) = self.player.current_apple() {
            body = body
                .child(self.apple_tile(&song.source, 96.))
                .child(self.heading(song.title.clone(), 24.))
                .child(self.note(song.artist.clone()))
                .child(self.note(self.tr(
                    "Apple Music · Playback unavailable",
                    "Apple Music · 再生できません",
                )));
        } else {
            body = body
                .child(self.heading(self.tr("No track selected", "曲が選択されていません"), 26.));
        }
        body = body.child(self.note(self.tr("Up next", "次に再生")));
        let q = self.player.view.latest().queue.clone();
        let first = q.current_index().map_or(0, |i| i + 1);
        if first >= q.entries().len() {
            body = body.child(self.note(self.tr("Nothing queued", "キューは空です")));
        }
        for i in first..(first + 3).min(q.entries().len()) {
            body = body.child(self.queue_row(&q, i, true, cx));
        }
        col().size_full().child(
            col()
                .size_full()
                .id("np-scroll")
                .overflow_y_scroll()
                .child(body),
        )
    }
    fn panel_body(&self, p: Panel, cx: &mut Context<Self>) -> Div {
        match p {
            Panel::NowPlaying => self.now_playing(cx),
            Panel::Queue => self.queue_list(cx),
            Panel::Lyrics => {
                let mut d = col().size_full().p_4().justify_center();
                if let Some(i) = self.player.current() {
                    d = d.child(self.lyric_lines(i, cx));
                } else {
                    d = d.child(self.note(self.tr("No track selected", "曲が選択されていません")));
                }
                d
            }
        }
    }
    pub fn panel(&self, p: Panel, cx: &mut Context<Self>) -> Div {
        let mut tabs = row().gap_1().bg(self.color(2)).p_1().rounded_full();
        for (index, (tab, label)) in [
            (Panel::NowPlaying, self.tr("Now Playing", "再生中")),
            (Panel::Queue, self.tr("Queue", "キュー")),
            (Panel::Lyrics, self.tr("Lyrics", "歌詞")),
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                self.button(("panel-tab", index), Intent::ShowPanel(tab), cx)
                    .text_size(px(13.))
                    .px_3()
                    .h(px(30.))
                    .when(tab == p, |d| d.bg(self.color(4)).text_color(self.color(0)))
                    .child(label),
            );
        }
        self.card()
            .w(px(380.))
            .flex_none()
            .h_full()
            .occlude()
            .overflow_hidden()
            .child(
                row()
                    .justify_between()
                    .p_3()
                    .flex_none()
                    .child(tabs)
                    .child(self.icon("close-panel", X, Intent::Panel(p), cx)),
            )
            .child(col().flex_1().min_h_0().child(self.panel_body(p, cx)))
    }
    fn mini_button(
        &self,
        id: &'static str,
        icon: &'static str,
        action: Intent,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.button(id, action, cx)
            .size(px(32.))
            .flex_none()
            .hover(|d| d.bg(rgba(0xffffff22)))
            .when(active, |d| d.bg(rgba(0xffffff33)))
            .child(
                svg()
                    .data(icon.as_bytes())
                    .text_color(rgb(0xffffff))
                    .size(px(18.)),
            )
    }
    pub fn mini_controls(&self, cx: &mut Context<Self>) -> Div {
        let mut root = col()
            .size_full()
            .bg(rgb(0x101010))
            .text_color(rgb(0xffffff))
            .relative()
            .overflow_hidden();
        if let Some((_, bg)) = &self.compact.backdrop {
            root = root.child(
                img(bg.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            );
        }
        let i = self.player.current();
        let snap = self.player.view.latest();
        let mut head = row()
            .items_end()
            .h(px(88.))
            .px_3()
            .pb_1()
            .gap_3()
            .flex_none()
            .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move());
        if let Some(i) = i {
            let song = &self.player.songs[i];
            head = head.child(self.cover(i, 64.)).child(
                col()
                    .min_w_0()
                    .gap_1()
                    .flex_1()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .child(song.title.clone()),
                    )
                    .child(div().truncate().text_size(px(12.)).child(format!(
                        "{} · {}",
                        self.byline(i),
                        song.album
                    )))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_family("Geist Mono")
                            .child(self.chip(i)),
                    ),
            );
        } else if let Some(song) = self.player.current_apple() {
            head = head.child(self.apple_tile(&song.source, 60.)).child(
                col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(song.title.clone()))
                    .child(self.note(self.tr(
                        "Apple Music · Playback unavailable",
                        "Apple Music · 再生できません",
                    ))),
            );
        } else {
            head = head.child(self.tr("No track selected", "曲が選択されていません"));
        }
        let mut window_controls = row().absolute().right_1().top_0();
        for (id, icon, action) in [
            ("mini-min", MINUS, Intent::Minimize),
            ("exit-mini", MAXIMIZE, Intent::Mini),
            ("mini-close", X, Intent::Close),
        ] {
            window_controls =
                window_controls.child(self.mini_button(id, icon, action, false, cx).size(px(24.)));
        }
        let bar = row()
            .flex_none()
            .h(px(42.))
            .px_2()
            .gap_1()
            .child(self.mini_button(
                "mini-mixer",
                if snap.volume == 0 { VOLUME_X } else { VOLUME_2 },
                Intent::Popup(Popup::Volume),
                self.controls.open == Some(Popup::Volume),
                cx,
            ))
            .child(self.mini_button(
                "mini-more",
                ELLIPSIS,
                Intent::Popup(Popup::More),
                self.controls.open == Some(Popup::More),
                cx,
            ));
        let mut tray = row().justify_center().gap_2().flex_1().min_w_0();
        match self.controls.open {
            Some(Popup::Volume) => tray = tray.px_3().child(self.mini_volume(cx)),
            Some(Popup::More) => {
                if let Some(i) = i {
                    tray = tray.child(self.mini_button(
                        "mini-like",
                        HEART,
                        Intent::Like(i),
                        self.likes.contains(&i),
                        cx,
                    ));
                }
                tray = tray
                    .child(self.mini_button(
                        "mini-shuffle",
                        SHUFFLE,
                        Intent::Shuffle,
                        snap.queue.shuffled(),
                        cx,
                    ))
                    .child(self.mini_button(
                        "mini-repeat",
                        if snap.queue.repeat() == Repeat::One {
                            REPEAT_1
                        } else {
                            REPEAT
                        },
                        Intent::Repeat,
                        snap.queue.repeat() != Repeat::Off,
                        cx,
                    ));
            }
            _ => {
                for (id, icon, action) in [
                    ("mini-prev", SKIP_BACK, Intent::Previous),
                    (
                        "mini-toggle",
                        if snap.phase == Phase::Playing {
                            PAUSE
                        } else {
                            PLAY
                        },
                        Intent::Toggle,
                    ),
                    ("mini-next", SKIP_FORWARD, Intent::Next),
                ] {
                    tray = tray.child(self.mini_button(id, icon, action, false, cx).size(px(38.)));
                }
            }
        }
        root = root
            .child(head)
            .child(self.progress(cx))
            .child(
                bar.child(tray)
                    .child(self.mini_button(
                        "mini-lyrics",
                        CAPTIONS,
                        Intent::MiniPanel(Panel::Lyrics),
                        self.compact.panel == Some(Panel::Lyrics),
                        cx,
                    ))
                    .child(self.mini_button(
                        "mini-queue",
                        LIST_MUSIC,
                        Intent::MiniPanel(Panel::Queue),
                        self.compact.panel == Some(Panel::Queue),
                        cx,
                    )),
            )
            .child(window_controls);
        if let Some(p) = self.compact.panel {
            root = root.child(
                col()
                    .min_h_0()
                    .flex_1()
                    .pt_2()
                    .bg(rgba(0x00000044))
                    .when(p == Panel::Queue, |d| {
                        d.child(
                            row().justify_end().pr_3().child(
                                self.button("clear", Intent::ClearQueue, cx)
                                    .child(self.tr("Clear queue", "キューをクリア")),
                            ),
                        )
                    })
                    .child(col().flex_1().min_h_0().child(self.panel_body(p, cx))),
            );
        }
        root
    }
}
