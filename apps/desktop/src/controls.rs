use super::*;
use echovault_core::Repeat;
use echovault_domain::Session;
use icons::*;

#[derive(Copy, Clone, Eq, PartialEq)]
pub enum Popup {
    More,
    Volume,
    Equalizer,
    Signal,
    Presets,
}

#[derive(Default)]
pub struct Controls {
    pub open: Option<Popup>,
    before_mute: u16,
    drag: Option<Drag>,
    pub seek_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub volume_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
}
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Seek(Session, u64),
    Volume(bool),
    Band(usize),
}
impl Target {
    fn vertical(self) -> bool {
        matches!(self, Self::Volume(true) | Self::Band(_))
    }
    fn action(self, f: f32, session: Option<Session>) -> Option<Intent> {
        let f = f.clamp(0., 1.);
        match self {
            Self::Seek(id, ms) => (Some(id) == session)
                .then_some(Intent::Seek(id, (ms as f64 * f as f64).round() as u64)),
            Self::Volume(_) => Some(Intent::Volume((100. * f).round() as u16 * 100)),
            Self::Band(n) => Some(Intent::Equalize(n, (24. * f).round() as i8 - 12)),
        }
    }
}
#[derive(Clone, Copy)]
struct Drag {
    target: Target,
    bounds: Bounds<Pixels>,
    fraction: f32,
}
impl Drag {
    fn update(&mut self, p: Point<Pixels>) {
        let b = self.bounds;
        self.fraction = if self.target.vertical() {
            1. - f32::from(p.y - b.origin.y) / f32::from(b.size.height).max(1.)
        } else {
            f32::from(p.x - b.origin.x) / f32::from(b.size.width).max(1.)
        }
        .clamp(0., 1.);
    }
}

const PRESETS: [(&str, [i8; 10]); 12] = [
    ("Flat", [0; 10]),
    ("Bass Booster", [6, 5, 4, 2, 0, 0, 0, 0, 0, 0]),
    ("Bass Reducer", [-6, -5, -4, -2, 0, 0, 0, 0, 0, 0]),
    ("Treble Booster", [0, 0, 0, 0, 0, 1, 2, 4, 5, 6]),
    ("Treble Reducer", [0, 0, 0, 0, 0, -1, -2, -4, -5, -6]),
    ("Vocal Booster", [-2, -2, -1, 1, 3, 4, 3, 1, 0, -1]),
    ("Rock", [4, 3, 2, 0, -1, 0, 2, 3, 4, 4]),
    ("Pop", [-1, 1, 3, 3, 1, -1, -1, 1, 2, 2]),
    ("Jazz", [3, 2, 1, 2, -1, -1, 0, 1, 2, 3]),
    ("Classical", [4, 3, 2, 1, -1, -1, 0, 2, 3, 4]),
    ("Electronic", [5, 4, 1, 0, -2, 2, 1, 1, 4, 5]),
    ("Acoustic", [3, 3, 2, 1, 1, 2, 3, 3, 2, 2]),
];

fn time(sec: u64) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}
fn glyph(label: &'static str, size: f32, color: Rgba) -> Div {
    div()
        .size(px(size))
        .child(svg().text_color(color).data(label.as_bytes()).size_full())
}
impl Shell {
    pub fn cycle_repeat(&mut self) {
        let next = match self.player.view.latest().queue.repeat() {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.player.send(Command::Repeat(next));
    }
    pub fn mute(&mut self) {
        let v = self.player.view.latest().volume;
        let next = if v == 0 {
            self.controls.before_mute.max(100)
        } else {
            self.controls.before_mute = v;
            0
        };
        self.player.send(Command::Volume(next));
    }
    pub fn equalize(&mut self, band: Option<(usize, i8)>) {
        let mut settings = self.player.view.latest().local_output.clone();
        if let Some((n, db)) = band {
            settings.eq_db[n] = db;
        } else {
            settings.eq_db = [0; 10];
        }
        self.player.send(Command::Configure(settings));
    }
    pub fn preset(&mut self, n: usize) {
        self.controls.open = Some(Popup::Equalizer);
        let mut settings = self.player.view.latest().local_output.clone();
        settings.eq_db = PRESETS[n].1;
        self.player.send(Command::Configure(settings));
    }
    pub fn drag_move(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            if self.controls.drag.take().is_some() {
                cx.notify();
            }
            return;
        }
        if let Some(mut drag) = self.controls.drag {
            drag.update(e.position);
            self.controls.drag = Some(drag);
            if matches!(drag.target, Target::Volume(_))
                && let Some(a) = drag.target.action(drag.fraction, None)
            {
                self.act(a, w);
            }
            cx.notify();
        }
    }
    pub fn drag_end(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut drag) = self.controls.drag.take() {
            drag.update(e.position);
            if let Some(a) = drag
                .target
                .action(drag.fraction, self.player.view.latest().session)
            {
                self.act(a, w);
            }
            cx.notify();
        }
    }
    fn slider(
        &self,
        id: impl Into<ElementId>,
        target: Target,
        value: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let bounds = match target {
            Target::Seek(..) => self.controls.seek_bounds.clone(),
            Target::Volume(_) => self.controls.volume_bounds.clone(),
            Target::Band(_) => Default::default(),
        };
        let region = bounds.clone();
        let hit = canvas(move |area, _, _| region.set(area), |_, _, _, _| {})
            .absolute()
            .size_full();
        let progress = self
            .controls
            .drag
            .filter(|d| d.target == target)
            .map_or(value, |d| d.fraction)
            .clamp(0., 1.);
        let vertical = target.vertical();
        let seek = matches!(target, Target::Seek(..));
        let mut line = div().relative().rounded_full().bg(self.color(6));
        let mut fill = div().absolute().rounded_full().bg(self.color(9));
        let thumb = div()
            .absolute()
            .size(px(12.))
            .rounded_full()
            .bg(self.color(4));
        line = if vertical {
            fill = fill.bottom_0().w_full().h(relative(progress));
            line.w(px(4.))
                .h_full()
                .child(fill)
                .child(thumb.left(px(-4.)).bottom(relative(progress)).mb(px(-6.)))
        } else {
            fill = fill.h_full().w(relative(progress));
            line.h(px(4.))
                .w_full()
                .child(fill)
                .when(!seek || self.controls.drag.is_some(), |l| {
                    l.child(thumb.top(px(-4.)).left(relative(progress)).ml(px(-6.)))
                })
        };
        let slider = row()
            .id(id)
            .relative()
            .justify_center()
            .cursor_pointer()
            .child(hit)
            .child(line)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    let mut drag = Drag {
                        target,
                        bounds: bounds.get(),
                        fraction: 0.,
                    };
                    drag.update(e.position);
                    s.controls.drag = Some(drag);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        let slider = if vertical {
            slider.w(px(24.)).h(px(120.))
        } else if seek {
            slider.h(px(26.)).items_end().pb(px(2.)).flex_1()
        } else {
            slider.h(px(24.))
        };
        slider.when(matches!(target, Target::Volume(_)), |el| {
            el.on_scroll(cx.listener(|s, e: &ScrollEvent, w, cx| {
                let y = e.delta.pixel_delta(px(16.)).y;
                if y != px(0.) {
                    s.step_volume(if y > px(0.) { 200 } else { -200 }, w);
                }
                cx.stop_propagation();
                cx.notify();
            }))
        })
    }
    pub fn step_volume(&mut self, delta: i32, w: &mut Window) {
        let v = self.player.view.latest().volume as i32;
        self.act(Intent::Volume((v + delta).clamp(0, 10000) as u16), w);
    }
    pub fn step_time(&mut self, seconds: i64, w: &mut Window) {
        let duration = self.track_duration();
        if duration > 0. {
            let ms = (duration * 1000.) as i64;
            let snap = self.player.view.latest();
            let Some(session) = snap.session else {
                return;
            };
            let at = snap.position.elapsed.as_millis() as i64;
            self.act(
                Intent::Seek(session, (at + seconds * 1000).clamp(0, ms.max(0)) as u64),
                w,
            );
        }
    }
    fn control(
        &self,
        id: &'static str,
        icon: &'static str,
        intent: Intent,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.icon(id, icon, intent, cx)
            .relative()
            .text_color(if active { self.color(9) } else { self.color(5) })
            .when(active, |b| {
                b.child(
                    div()
                        .absolute()
                        .bottom(px(2.))
                        .size(px(4.))
                        .rounded_full()
                        .bg(self.color(9)),
                )
            })
    }
    fn transport(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let snap = self.player.view.latest();
        let q = &snap.queue;
        let pos = q.selected().and_then(|e| {
            q.entries()
                .iter()
                .position(|item| item.occurrence == e.occurrence)
        });
        let mut bar = row().flex_none().justify_center().gap_3();
        if !narrow {
            bar = bar.child(self.control("shuffle", SHUFFLE, Intent::Shuffle, q.shuffled(), cx));
        }
        let disabled = |label| {
            row()
                .size(px(36.))
                .justify_center()
                .opacity(0.4)
                .child(glyph(label, 18., self.color(4)))
        };
        bar = if pos.is_some_and(|i| i > 0) {
            bar.child(self.icon("prev", SKIP_BACK, Intent::Previous, cx))
        } else {
            bar.child(disabled(SKIP_BACK))
        };
        let play = row()
            .justify_center()
            .size(px(40.))
            .rounded_full()
            .bg(self.color(4))
            .text_color(self.color(0))
            .child(glyph(
                if snap.phase == Phase::Playing {
                    PAUSE
                } else {
                    PLAY
                },
                20.,
                self.color(0),
            ));
        bar =
            if snap.entry.is_some() || !snap.queue.entries().is_empty() {
                bar.child(play.id("toggle").cursor_pointer().on_click(cx.listener(
                    |s, _, w, cx| {
                        s.act(Intent::Toggle, w);
                        cx.notify();
                    },
                )))
            } else {
                bar.child(play.opacity(0.35))
            };
        bar = if pos.is_some_and(|i| i + 1 < q.entries().len()) {
            bar.child(self.icon("next", SKIP_FORWARD, Intent::Next, cx))
        } else {
            bar.child(disabled(SKIP_FORWARD))
        };
        if !narrow {
            bar = bar.child(self.control(
                "repeat",
                if q.repeat() == Repeat::One {
                    REPEAT_1
                } else {
                    REPEAT
                },
                Intent::Repeat,
                q.repeat() != Repeat::Off,
                cx,
            ));
        }
        bar
    }
    fn meter(&self, v: impl Into<SharedString>) -> Div {
        self.note(v)
            .font_family("Geist Mono")
            .text_size(px(12.))
            .line_height(px(14.))
            .flex_none()
    }
    fn track_duration(&self) -> f64 {
        self.player.current().map_or(self.yt_screen.duration, |i| {
            self.player.songs[i].duration.max(0.)
        })
    }
    pub fn remote_status(&self, source: &echovault_domain::SourceId) -> String {
        let name = source.label();
        match self.player.view.latest().phase {
            Phase::Failed(_) => format!(
                "{} · {}",
                name,
                self.tr("Playback unavailable", "再生できません")
            ),
            Phase::Resolving | Phase::Buffering => {
                format!("{} · {}", name, self.tr("Loading…", "読み込み中…"))
            }
            _ => name.to_owned(),
        }
    }
    pub fn progress(&self, cx: &mut Context<Self>) -> Div {
        let snap = self.player.view.latest();
        let duration = self.track_duration();
        let secs = snap.position.elapsed.as_secs_f64();
        let at = self
            .controls
            .drag
            .filter(|d| matches!(d.target, Target::Seek(..)))
            .map_or(secs, |d| duration * d.fraction as f64);
        let mut progress = row()
            .items_end()
            .px_4()
            .pt_3()
            .when(self.mini, |d| d.pt_0().px_3().h(px(26.)))
            .gap_3()
            .child(self.meter(time(at as u64)).min_w(px(36.)));
        progress = if let Some(session) = snap.session
            && duration > 0.
        {
            progress.child(self.slider(
                "seek",
                Target::Seek(session, (duration * 1000.) as u64),
                (secs / duration) as f32,
                cx,
            ))
        } else {
            progress.child(
                row()
                    .h(px(26.))
                    .items_end()
                    .pb(px(2.))
                    .flex_1()
                    .child(div().rounded_full().bg(self.color(6)).h(px(4.)).w_full()),
            )
        };
        progress.child(
            self.meter(if duration > 0. {
                format!("-{}", time((duration - at).ceil() as u64))
            } else {
                "—".into()
            })
            .min_w(px(36.))
            .text_right(),
        )
    }
    fn details(&self, small: bool, cx: &mut Context<Self>) -> Div {
        let mut info = row().min_w_0().flex_1().gap_3();
        if let Some(i) = self.player.current() {
            let song = &self.player.songs[i];
            let artist = self
                .button("artist-link", Intent::Go(Page::Artist(i)), cx)
                .justify_start()
                .child(self.note(self.byline(i)));
            info = info
                .child(
                    self.button("cover", Intent::Panel(Panel::NowPlaying), cx)
                        .flex_none()
                        .child(self.cover(i, if small { 40. } else { 60. })),
                )
                .child(
                    col()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(song.title.clone()),
                        )
                        .when_else(
                            matches!(self.player.view.latest().phase, Phase::Failed(_)),
                            |b| {
                                b.child(
                                    self.note(self.tr("Playback failed", "再生に失敗しました"))
                                        .text_color(rgb(0xe5594a)),
                                )
                            },
                            |b| b.child(artist),
                        ),
                );
            if !small {
                info = info.child(self.control(
                    "heart",
                    HEART,
                    Intent::Like(i),
                    self.likes.contains(&i),
                    cx,
                ));
            }
        } else if let Some(song) = self.player.current_catalog() {
            info = info
                .child(
                    self.button("apple-current", Intent::Panel(Panel::NowPlaying), cx)
                        .child(self.catalog_tile(&song.source, if small { 40. } else { 60. })),
                )
                .child(
                    col()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(song.title.clone()),
                        )
                        .child(self.note(song.artist.clone()))
                        .child(self.note(self.remote_status(&song.source))),
                );
        } else {
            info = info
                .child(
                    row()
                        .flex_none()
                        .justify_center()
                        .size(px(if small { 40. } else { 60. }))
                        .rounded(px(10.))
                        .bg(self.color(7))
                        .text_color(self.color(5))
                        .child(glyph(MUSIC, 24., self.color(5))),
                )
                .child(
                    col()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(self.tr("No track selected", "曲が選択されていません")),
                        )
                        .child(self.note(self.tr("Unknown Artist", "不明なアーティスト"))),
                );
            if !small {
                info = info.child(glyph(HEART, 17., self.color(4)).opacity(0.4));
            }
        }
        info
    }

    fn volume_icon(&self) -> &'static str {
        if self.player.view.latest().volume == 0 {
            VOLUME_X
        } else {
            VOLUME_2
        }
    }
    pub fn mini_volume(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        self.slider(
            "mini-volume",
            Target::Volume(false),
            self.player.view.latest().volume as f32 / 10000.,
            cx,
        )
        .flex_1()
    }
    pub fn player_bar(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let w = width - 16.;
        let narrow = w <= 820.;
        let compact = w < 1240.;
        let snap = self.player.view.latest();
        let mut footer = self.card().shadow_lg().flex_none();
        if self.controls.open == Some(Popup::Signal)
            && let Some(i) = self.player.current()
        {
            let hz = |v: Option<u32>| v.map_or("—".into(), |v| format!("{v} Hz"));
            let q = snap.quality;
            let mut readout = row().px_4().pt_3().gap_5().flex_wrap();
            for (stage, text) in [
                (self.tr("Source", "ソース"), self.chip(i)),
                (self.tr("Decoded", "デコード"), hz(q.decoded_hz)),
                (
                    self.tr("Processing", "処理"),
                    match q.processing_active {
                        Some(true) => self.tr("Active", "有効"),
                        Some(false) => self.tr("Off", "オフ"),
                        None => "—",
                    }
                    .into(),
                ),
                (self.tr("Output", "出力"), hz(q.output_hz)),
                (self.tr("Device", "デバイス"), hz(q.device_hz)),
            ] {
                readout = readout.child(
                    col()
                        .gap_1()
                        .child(self.note(stage))
                        .child(self.meter(text)),
                );
            }
            footer = footer.child(readout);
        }
        let mut tools = row()
            .justify_end()
            .min_w_0()
            .gap_3()
            .when(!narrow, |r| r.flex_1());
        if let Some(i) = self.player.current()
            && !narrow
        {
            tools = tools.child(
                self.button("signal", Intent::Popup(Popup::Signal), cx)
                    .px_2()
                    .py_1()
                    .border_1()
                    .border_color(self.color(6))
                    .rounded_md()
                    .child(self.meter(self.chip(i))),
            );
        }
        let mut actions = row();
        if !narrow {
            for (panel, id, label) in [
                (Panel::Queue, "queue-bar", LIST_MUSIC),
                (Panel::Lyrics, "lyrics", CAPTIONS),
            ] {
                actions = actions.child(self.control(
                    id,
                    label,
                    Intent::Panel(panel),
                    self.layout.panel == Some(panel),
                    cx,
                ));
            }
        }
        tools = tools.child(actions.child(self.control(
            "more-player",
            ELLIPSIS,
            Intent::Popup(Popup::More),
            self.controls.open == Some(Popup::More),
            cx,
        )));
        tools = if compact {
            tools.child(self.control(
                "volume-pop",
                self.volume_icon(),
                Intent::Popup(Popup::Volume),
                self.controls.open == Some(Popup::Volume),
                cx,
            ))
        } else {
            tools.child(
                row()
                    .gap_2()
                    .child(self.icon("mute", self.volume_icon(), Intent::Mute, cx))
                    .child(
                        self.slider(
                            "volume",
                            Target::Volume(false),
                            snap.volume as f32 / 10000.,
                            cx,
                        )
                        .w(px((w * 0.06).clamp(64., 104.))),
                    )
                    .child(
                        self.meter(format!("{}", (snap.volume + 50) / 100))
                            .w(px(24.)),
                    ),
            )
        };
        let center = if narrow {
            (w * 0.37).clamp(150., 300.)
        } else {
            (w * 0.38).clamp(300., 720.).min((w - 560.).max(230.))
        };
        let controls = row()
            .h(px(76.))
            .flex_none()
            .px_4()
            .gap_4()
            .when(narrow, |r| r.px_3().gap_2())
            .child(self.details(w < 560., cx))
            .child(self.transport(narrow, cx).w(px(center)))
            .child(tools);
        col()
            .px_2()
            .pb_2()
            .flex_none()
            .child(footer.child(self.progress(cx)).child(controls))
    }
    pub fn control_popup(&self, cx: &mut Context<Self>) -> Option<Div> {
        let open = self.controls.open?;
        let snap = self.player.view.latest();
        let mut popup = self
            .card()
            .bg(self.color(2))
            .absolute()
            .right_4()
            .bottom_2()
            .p_3()
            .shadow_lg()
            .gap_2();
        match open {
            Popup::Signal => return None,
            Popup::Volume => {
                popup = popup
                    .items_center()
                    .gap_3()
                    .child(self.meter(format!("{}", (snap.volume + 50) / 100)))
                    .child(self.slider(
                        "vertical-volume",
                        Target::Volume(true),
                        snap.volume as f32 / 10000.,
                        cx,
                    ))
                    .child(self.icon("pop-mute", self.volume_icon(), Intent::Mute, cx));
            }
            Popup::More => {
                for (id, icon, text, a) in [
                    (
                        "eq",
                        SLIDERS_HORIZONTAL,
                        self.tr("Equalizer", "イコライザ"),
                        Intent::Popup(Popup::Equalizer),
                    ),
                    (
                        "immersive",
                        MAXIMIZE,
                        self.tr("Immersive mode", "没入モード"),
                        Intent::Go(Page::Immersive),
                    ),
                    (
                        "mini",
                        PICTURE_IN_PICTURE_2,
                        self.tr("Mini player", "ミニプレーヤー"),
                        Intent::Mini,
                    ),
                ] {
                    popup = popup.child(
                        self.button(id, a, cx)
                            .justify_start()
                            .px_3()
                            .h(px(36.))
                            .gap_3()
                            .rounded_md()
                            .child(glyph(icon, 16., self.color(4)))
                            .child(text),
                    );
                }
            }
            Popup::Presets => {
                for (n, (label, _)) in PRESETS.iter().enumerate() {
                    popup = popup.gap_0().child(
                        self.button(("preset", n), Intent::Preset(n), cx)
                            .py_1()
                            .px_3()
                            .child(*label),
                    );
                }
            }
            Popup::Equalizer => {
                let output = &snap.local_output;
                let preset = PRESETS
                    .iter()
                    .find(|(_, bands)| bands == &output.eq_db)
                    .map_or(self.tr("Custom", "カスタム"), |(label, _)| *label);
                popup = popup.p_5().gap_4().child(
                    row()
                        .justify_between()
                        .child(self.tr("10-band equalizer", "10バンドイコライザ"))
                        .child(
                            self.button("preset-select", Intent::Popup(Popup::Presets), cx)
                                .bg(self.color(3))
                                .px_3()
                                .py_1()
                                .child(preset),
                        )
                        .child(
                            self.button("reset-eq", Intent::ResetEq, cx)
                                .px_2()
                                .child(self.tr("Reset", "リセット")),
                        )
                        .child(self.icon("close-eq", X, Intent::Popup(Popup::Equalizer), cx)),
                );
                let mut bands = row().gap_4();
                for (n, freq) in [
                    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
                ]
                .into_iter()
                .enumerate()
                {
                    let target = Target::Band(n);
                    let v = self
                        .controls
                        .drag
                        .filter(|d| d.target == target)
                        .map_or(output.eq_db[n], |d| (d.fraction * 24.).round() as i8 - 12);
                    bands = bands.child(
                        col()
                            .gap_3()
                            .items_center()
                            .w(px(30.))
                            .child(self.meter(format!("{v:+}")))
                            .child(self.slider(("band", n), target, (v as f32 + 12.) / 24., cx))
                            .child(self.meter(freq)),
                    );
                }
                popup = if snap.session.is_none() || output.bit_perfect || output.dop {
                    popup.child(self.note(self.tr(
                        "Requires active local playback with processing enabled.",
                        "処理が有効なローカル再生が必要です。",
                    )))
                } else {
                    popup.child(bands)
                };
                if snap.control_error.is_some() {
                    popup = popup
                        .child(self.note(self.tr("Setting unavailable", "設定を利用できません")));
                }
            }
        }
        Some(popup)
    }
}
#[cfg(test)]
mod tests {
    use super::{Drag, Intent, PRESETS, Target};
    use echovault_domain::{Generation, QueueEntryId, Session};
    use gpui::{Bounds, point, px, size};
    #[test]
    fn stale_drag_cannot_seek_another_session() {
        let id = Session {
            occurrence: QueueEntryId(1),
            generation: Generation(3),
        };
        let t = Target::Seek(id, 12000);
        assert!(matches!(
            t.action(0.25, Some(id)),
            Some(Intent::Seek(_, 3000))
        ));
        assert!(
            t.action(
                0.5,
                Some(Session {
                    generation: Generation(4),
                    ..id
                })
            )
            .is_none()
        );
        assert!(t.action(0.5, None).is_none());
    }
    #[test]
    fn slider_orientation_range_and_presets() {
        let mut drag = Drag {
            bounds: Bounds::new(point(px(10.), px(20.)), size(px(100.), px(200.))),
            target: Target::Volume(true),
            fraction: 0.,
        };
        drag.update(point(px(60.), px(70.)));
        assert_eq!(drag.fraction, 0.75);
        drag.target = Target::Volume(false);
        drag.update(point(px(60.), px(70.)));
        assert_eq!(drag.fraction, 0.5);
        assert!(matches!(
            drag.target.action(2., None),
            Some(Intent::Volume(10000))
        ));
        assert!(matches!(
            Target::Band(4).action(-1., None),
            Some(Intent::Equalize(4, -12))
        ));
        assert!(
            PRESETS
                .iter()
                .all(|(_, bands)| bands.iter().all(|v| (-12..=12).contains(v)))
        );
    }
}
