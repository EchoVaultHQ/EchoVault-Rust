#![forbid(unsafe_code)]
mod apple;
mod apple_web;
mod browse;
mod controls;
mod countries;
mod field;
mod globe;
mod home;
mod icons;
mod insights;
mod ipc;
mod measure;
mod navigation;
mod panels;
mod platform;
mod runtime;
mod search;
mod settings;
use field::Target;
mod surfaces;
mod youtube;
mod youtube_player;
use echovault_core::{Command, Phase};
use echovault_desktop::{Layout, Panel};
use echovault_providers::Operation;
use gpui::{prelude::*, *};
use runtime::Runtime;
use std::{sync::Arc, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Songs,
    Library,
    Artists,
    Map,
    Country([u8; 2]),
    Genre(usize),
    Stats,
    Artist(usize),
    Album(usize),
    Search,
    Apple,
    Youtube,
    YoutubeDetail(usize),
    Enhance,
    Media,
    Liked,
    Playlists,
    Playlist(i64),
    Settings,
    Profile,
    Immersive,
}
#[derive(Clone, Copy)]
enum Intent {
    Go(Page),
    Tab(usize),
    Drawer(navigation::Drawer),
    CreateList,
    TopTrack(usize),
    Back,
    Forward,
    Play(usize),
    PlayRow(usize),
    SortMenu,
    Sort(usize),
    Jump(usize),
    PlayGroup(Page, bool),
    Select(echovault_domain::QueueEntryId),
    Remove(echovault_domain::QueueEntryId),
    ClearQueue,
    ShowPanel(Panel),
    MiniPanel(Panel),
    Shelf(usize, usize),
    Shuffle,
    Repeat,
    Mute,
    Popup(controls::Popup),
    Equalize(usize, i8),
    ResetEq,
    Preset(usize),
    Minimize,
    Maximize,
    Close,
    Featured,
    UndoQueue,
    RefreshHome,
    ScrollShelf(usize, i8),
    Toggle,
    Next,
    Previous,
    Panel(Panel),
    Theme,
    Locale,
    Motion,
    Tour(Option<usize>),
    Menu(usize),
    Queue(usize),
    Like(usize),
    Membership(usize, Option<i64>),
    Mini,
    Volume(u16),
    Seek(echovault_domain::Session, u64),
    LyricSeek(i64, u64),
}
struct Shell {
    apple: apple::Discovery,
    youtube: youtube::Search,
    yt_screen: youtube_player::Screen,
    player: Runtime,
    home_data: home::HomeData,
    browse: browse::Browse,
    controls: controls::Controls,
    focus: FocusHandle,
    page: Page,
    back: Vec<Page>,
    forward: Vec<Page>,
    globe: globe::Globe,
    countries: countries::Countries,
    nav: navigation::Nav,
    insights: insights::Stats,
    settings: settings::Settings,
    input: Target,
    editor: field::Editor,
    command_index: usize,
    command_scroll: ScrollHandle,
    query: String,
    matches: Vec<usize>,
    searching: bool,
    expanded: bool,
    search_task: Option<Task<()>>,
    layout: Layout,
    light: bool,
    ja: bool,
    mini: bool,
    compact: panels::Mini,
    scanning: Option<Arc<runtime::Progress>>,
    scan_result: Option<String>,
    watching: bool,
    watch_after: std::time::Instant,
    tour: Option<usize>,
    menu: Option<usize>,
    likes: Vec<usize>,
    art: Vec<Arc<RenderImage>>,
}
fn row() -> Div {
    div().flex().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn art(seed: usize) -> Arc<RenderImage> {
    let colors = [
        [32, 88, 112],
        [186, 88, 49],
        [178, 148, 97],
        [58, 47, 90],
        [150, 69, 81],
        [47, 97, 75],
    ];
    let c = colors[seed % 6];
    let pixels = image::RgbaImage::from_fn(320, 320, |x, y| {
        let u = x as f32 / 320.;
        let v = y as f32 / 320.;
        let sun = ((u - 0.33 - (seed % 3) as f32 * 0.14).hypot(v - 0.34)) < 0.155;
        let mut light = 1.6 - v;
        for layer in 0..5 {
            let n = (layer + seed * 5) as f32;
            if v > 0.48
                + 0.09 * layer as f32
                + 0.1 * (u * 5. + n).sin()
                + 0.035 * (u * 14. + n * 2.).cos()
            {
                light = 0.83 - layer as f32 * 0.17;
            }
        }
        let grain = ((x * 977 + y * 223 + x * y * 173) % 31) as f32 - 15.;
        let channel = |i: usize| {
            ((if sun && light > 0.84 {
                [255., 225., 173.][i]
            } else {
                c[i] as f32 * light + 7.
            }) + grain) as u8
        };
        image::Rgba([channel(2), channel(1), channel(0), 255])
    });
    Arc::new(RenderImage::new([image::Frame::new(pixels)]))
}
impl Shell {
    fn tr(&self, en: &'static str, ja: &'static str) -> &'static str {
        if self.ja { ja } else { en }
    }
    fn color(&self, index: usize) -> Rgba {
        rgb(if self.light {
            [
                0xf6f3ee, 0xefebe4, 0xffffff, 0xddd7cc, 0x1c1a17, 0x5c574f, 0xc5beb0, 0xe6e1d8,
                0x8f897f, 0x6c5ce7, 0xffffff,
            ]
        } else {
            [
                0, 0x0a0a0a, 0x141414, 0x232323, 0xededed, 0xa0a0a0, 0x333333, 0x1a1a1a, 0x828282,
                0xededed, 0,
            ]
        }[index])
    }
    fn heading(&self, s: impl Into<SharedString>, size: f32) -> Div {
        div()
            .font_family(if self.ja { "Yu Gothic UI" } else { "Georgia" })
            .text_size(px(size))
            .line_height(px(size * 1.1))
            .truncate()
            .child(s.into())
    }
    fn card(&self) -> Div {
        col()
            .border_1()
            .border_color(self.color(3))
            .rounded(px(16.))
            .bg(self.color(1))
    }
    fn note(&self, s: impl Into<SharedString>) -> Div {
        div()
            .text_color(self.color(5))
            .text_size(px(13.))
            .truncate()
            .child(s.into())
    }
    fn cover(&self, index: usize, side: f32) -> impl IntoElement + use<> {
        img(self.artwork(index))
            .size(px(side))
            .rounded(px((side / 10.).min(16.)))
            .flex_none()
    }
    fn artwork(&self, index: usize) -> Arc<RenderImage> {
        self.player
            .images
            .get(&self.player.songs[index].id)
            .unwrap_or(
                &self.art[if self.player.fixture {
                    index % self.art.len()
                } else {
                    0
                }],
            )
            .clone()
    }
    fn button(
        &self,
        id: impl Into<ElementId>,
        action: Intent,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let over = if matches!(action, Intent::Close) {
            rgb(0xc42b1c)
        } else {
            self.color(3)
        };
        row()
            .id(id)
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .hover(move |s| s.bg(over))
            .on_click(cx.listener(move |this, _, win, cx| {
                this.act(action, win);
                cx.notify();
            }))
    }
    fn icon(
        &self,
        id: &'static str,
        label: &'static str,
        a: Intent,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.button(id, a, cx).size(px(36.)).flex_none().child(
            svg()
                .text_color(if id == "liked" {
                    rgb(0xffffff)
                } else {
                    self.color(4)
                })
                .data(label.as_bytes())
                .size(px(match id {
                    "home" | "songs" | "library" | "artists" | "apple" | "enhance" | "media"
                    | "back" | "forward" => 20.,
                    "minimize" | "maximize" | "close" => 14.,
                    _ => 17.,
                })),
        )
    }
    fn act(&mut self, a: Intent, w: &mut Window) {
        use Intent::*;
        self.menu = None;
        let was = self.page;
        if matches!(a, Go(_) | Tab(_) | Back | Forward | Mini) {
            self.finish_input();
            self.nav.open = None;
        }
        if !matches!(a, SortMenu) {
            self.browse.menu = false;
        }
        if !matches!(a, Popup(_) | Volume(_) | Mute | Equalize(..) | ResetEq) {
            self.controls.open = None;
        }
        match a {
            Minimize => w.minimize_window(),
            Maximize => w.zoom_window(),
            Close => w.remove_window(),
            Shuffle => {
                self.dispatch(ipc::Control::Shuffle, w);
            }
            Repeat => self.cycle_repeat(),
            Mute => self.mute(),
            Popup(p) => {
                self.controls.open = if self.controls.open == Some(p) {
                    None
                } else {
                    Some(p)
                }
            }
            Equalize(n, db) => self.equalize(Some((n, db))),
            ResetEq => self.equalize(None),
            Preset(n) => self.preset(n),
            Drawer(d) => self.toggle_nav(d),
            CreateList => self.create_playlist(),
            TopTrack(i) => {
                self.queue_from(self.insights.top.iter().map(|t| t.0).collect(), i, None)
            }
            Tab(index) => {
                self.act(Go(Page::Settings), w);
                self.select_tab(index);
            }
            Go(p) => {
                if p == Page::Profile {
                    self.select_tab(0);
                }
                if self.page != p {
                    self.back.push(self.page);
                    self.forward.clear();
                    self.page = p;
                }
            }
            Back => {
                if let Some(p) = self.back.pop() {
                    self.forward.push(self.page);
                    self.page = p;
                }
            }
            Forward => {
                if let Some(p) = self.forward.pop() {
                    self.back.push(self.page);
                    self.page = p;
                }
            }
            SortMenu => self.browse.menu = !self.browse.menu,
            Sort(n) => self.sort_grid(n),
            Jump(row) => self.browse.jump(row),
            PlayGroup(page, shuffle) => self.play_group(page, shuffle),
            PlayRow(n) => {
                let ids = self.filtered();
                self.queue_from(ids, n, None);
            }
            Select(id) => self.player.send(Command::Select(id)),
            Remove(id) => self.player.send(Command::Remove(id)),
            ClearQueue => self.player.send(Command::ClearQueue),
            ShowPanel(p) => self.layout.panel = Some(p),
            MiniPanel(p) => self.expand_mini(p, w),
            ScrollShelf(id, dir) => self.home_data.scroll(id, dir),
            RefreshHome => self.home_data.reload(&self.player),
            Shelf(id, n) => self.queue_from(self.home_data.shelves[id].clone(), n, Some(id)),
            Featured => {
                if let Some((id, i)) = self.home_data.featured() {
                    if self.player.current() == Some(i)
                        && matches!(
                            self.player.view.latest().phase,
                            Phase::Playing | Phase::Paused
                        )
                    {
                        self.act(Toggle, w);
                    } else {
                        self.act(Shelf(id, 0), w);
                    }
                }
            }
            UndoQueue => self.undo_queue(),
            Play(i) => {
                self.home_data.forget_queue();
                let entry = self.player.entry(i);
                self.player.send(Command::Play(entry));
            }
            Queue(i) => {
                let entry = self.player.entry(i);
                self.player.send(Command::Enqueue(entry));
            }
            Toggle => match self.player.view.latest().phase {
                Phase::Playing => self.player.send(Command::Control(Operation::Pause)),
                Phase::Paused => self.player.send(Command::Control(Operation::Resume)),
                Phase::Failed(_) => self.player.send(Command::Recover),
                Phase::Stopped if !self.player.view.latest().queue.entries().is_empty() => {
                    self.player.send(Command::Next)
                }
                Phase::Stopped if !self.player.songs.is_empty() => self.act(Play(0), w),
                _ => {}
            },
            Next => self.player.send(Command::Next),
            Previous => self.player.send(Command::Previous),
            Volume(v) => self.player.send(Command::Volume(v)),
            LyricSeek(id, t) => {
                let snap = self.player.view.latest();
                if let Some(session) = snap.session
                    && snap
                        .entry
                        .as_ref()
                        .is_some_and(|e| matches!(e.source,echovault_domain::SourceId::Local{content} if content==id as u64))
                {
                    self.act(Seek(session, t), w);
                }
            }
            Seek(session, t) => self
                .player
                .send(Command::SeekCurrent(session, Duration::from_millis(t))),
            Panel(p) => self.layout.toggle(p),
            Theme => {
                self.light = !self.light;
                let _ = self
                    .player
                    .db
                    .preference("theme", Some(if self.light { "paper" } else { "obsidian" }));
            }
            Locale => {
                self.ja = !self.ja;
                let _ = self
                    .player
                    .db
                    .preference("locale", Some(if self.ja { "ja" } else { "en" }));
            }
            Tour(n) => {
                if n.is_none() || n == Some(9) {
                    let _ = self
                        .player
                        .db
                        .preference("onboarding-completed:v1", Some("1"));
                }
                self.tour = n.filter(|v| *v < 9);
                if n == Some(9) {
                    self.act(Go(Page::Media), w);
                }
            }
            Motion => {
                self.layout.reduced_motion = !self.layout.reduced_motion;
                let _ = self.player.db.preference(
                    "motion",
                    Some(if self.layout.reduced_motion { "0" } else { "1" }),
                );
            }
            Menu(i) => self.menu = Some(i),
            Membership(i, target) => {
                let db = &self.player.db;
                let result = (|| -> echovault_storage::Result<()> {
                    let id = if let Some(id) = target {
                        id
                    } else {
                        db.create_list(&format!(
                            "{} {}",
                            self.tr("New Playlist", "新規プレイリスト"),
                            db.playlists()?.len() + 1
                        ))?
                    };
                    let source = echovault_domain::SourceId::Local {
                        content: self.player.songs[i].id as u64,
                    };
                    let account = echovault_domain::Account::SignedOut;
                    if let Some((n, _)) = db
                        .members(id, &account)?
                        .into_iter()
                        .find(|(_, s)| s == &source)
                    {
                        db.remove_member(id, n, &account)?;
                    } else {
                        db.add(id, &source, &account, false)?;
                    }
                    Ok(())
                })();
                if result.is_err() {
                    self.player.error = Some("Playlist update failed".into());
                }
            }
            Like(i) => {
                if self
                    .player
                    .db
                    .like(self.player.songs[i].id, !self.likes.contains(&i))
                    .is_err()
                {
                    self.player.error = Some("Like failed".into());
                    return;
                }
                if self.likes.contains(&i) {
                    self.likes.retain(|&n| n != i)
                } else {
                    self.likes.push(i)
                }
            }
            Mini => self.toggle_mini(w),
        }
        if was != self.page {
            if self.page == Page::Stats {
                self.insights = insights::Stats::read(&self.player, &self.countries);
            }
            if self.page == Page::Search && !self.editor.active {
                self.editor.set(self.query.clone());
                self.editor.blur();
            }
            if was == Page::Search && !self.editor.active {
                self.editor.set(String::new());
                self.editor.blur();
            }
            self.browse.reset();
            self.enter_detail();
        }
        if was != self.page && matches!(self.page, Page::Home | Page::Playlists) {
            self.home_data.reload(&self.player);
        }
    }
    fn dispatch(&mut self, cmd: ipc::Control, w: &mut Window) -> &'static str {
        let snap = self.player.view.latest();
        use ipc::Control::*;
        match cmd {
            Status => {
                return match snap.phase {
                    Phase::Playing => "playing",
                    Phase::Paused => "paused",
                    Phase::Failed(_) => "failed",
                    Phase::Stopped => "stopped",
                    _ => "pending",
                };
            }
            Show => w.activate_window(),
            Toggle => self.act(Intent::Toggle, w),
            Next => self.act(Intent::Next, w),
            Previous => self.act(Intent::Previous, w),
            Stop => self.player.send(Command::Stop),
            Louder => self
                .player
                .send(Command::Volume((snap.volume + 500).min(10000))),
            Quieter => self
                .player
                .send(Command::Volume(snap.volume.saturating_sub(500))),
            Shuffle => self.player.send(Command::Shuffle(
                (!snap.queue.shuffled()).then_some(snap.revision + 1),
            )),
        }
        "accepted"
    }
    fn request_search(&mut self, all: bool, cx: &mut Context<Self>) {
        self.search_task.take();
        self.expanded = all;
        self.matches.clear();
        self.searching = !self.query.trim().is_empty();
        cx.notify();
        if !self.searching {
            return;
        }
        let q = self.query.clone();
        let path = self.player.index_path();
        self.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(if all { 0 } else { 400 }))
                .await;
            let query = q.clone();
            let ids = cx
                .background_executor()
                .spawn(async move {
                    echovault_storage::library::matching_tracks(
                        &path,
                        &query,
                        if all { 100000 } else { 9 },
                    )
                })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                if s.query != q || s.expanded != all {
                    return;
                }
                s.searching = false;
                match ids {
                    Ok(ids) => {
                        s.matches = ids
                            .into_iter()
                            .filter_map(|id| {
                                s.player
                                    .songs
                                    .binary_search_by_key(&id, |song| song.id)
                                    .ok()
                            })
                            .collect()
                    }
                    Err(_) => s.player.error = Some("Library search unavailable".into()),
                }
                cx.notify();
            });
        }));
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "k" && (k.modifiers.control || k.modifiers.platform)
            || k.key == "/" && !self.editor.active
        {
            self.finish_input();
            self.editor.start(self.editor.text.clone());
            self.nav.open = None;
            self.command_index = 0;
            self.command_scroll.scroll_to_item(0);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.editor.active {
            self.search_key(k, w, cx);
            return;
        }
        let a = match k.key.as_str() {
            "left" if k.modifiers.alt => Intent::Back,
            "right" if k.modifiers.alt => Intent::Forward,
            "escape" if self.nav.open.is_some() => Intent::Drawer(self.nav.open.unwrap()),
            "escape" if self.browse.menu => Intent::SortMenu,
            "escape" if self.controls.open.is_some() => {
                self.controls.open = None;
                cx.notify();
                return;
            }
            "escape" if self.tour.is_some() => Intent::Tour(None),
            "escape" if self.menu.is_some() => {
                self.menu = None;
                cx.notify();
                return;
            }
            "escape" if self.mini && self.compact.panel.is_some() => {
                Intent::MiniPanel(self.compact.panel.unwrap())
            }
            "escape" if self.mini => Intent::Mini,
            "escape" if self.layout.panel.is_some() => Intent::Panel(self.layout.panel.unwrap()),
            "escape" => Intent::Back,
            "f8" => Intent::Toggle,
            "space" => Intent::Toggle,
            _ if k.modifiers.control || k.modifiers.platform => match k.key.as_str() {
                "right" => Intent::Next,
                "left" => Intent::Previous,
                "l" => Intent::Go(Page::Library),
                "1" => Intent::Go(Page::Home),
                "2" => Intent::Go(Page::Songs),
                "3" => Intent::Go(Page::Artists),
                "4" => Intent::Go(Page::Playlists),
                _ => return,
            },
            "right" | "left" => {
                self.step_time(if k.key == "right" { 5 } else { -5 }, w);
                cx.notify();
                return;
            }
            "up" | "down" => {
                self.step_volume(if k.key == "up" { 1000 } else { -1000 }, w);
                cx.notify();
                return;
            }
            "m" => Intent::Mute,
            "s" => Intent::Shuffle,
            "r" => Intent::Repeat,

            _ => return,
        };
        self.act(a, w);
        cx.notify();
    }
    fn top(&self, cx: &mut Context<Self>) -> Div {
        let title = row()
            .h(px(32.))
            .flex_none()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |e, w, _| {
                        if e.click_count == 2 {
                            w.zoom_window();
                        } else {
                            w.start_window_move();
                        }
                    }),
            )
            .child(
                self.icon("minimize", icons::MINUS, Intent::Minimize, cx)
                    .rounded_none()
                    .text_size(px(14.))
                    .w(px(46.))
                    .h_full(),
            )
            .child(
                self.icon("maximize", icons::SQUARE, Intent::Maximize, cx)
                    .rounded_none()
                    .text_size(px(12.))
                    .w(px(46.))
                    .h_full(),
            )
            .child(
                self.icon("close", icons::X, Intent::Close, cx)
                    .rounded_none()
                    .w(px(46.))
                    .h_full(),
            );
        col()
            .flex_none()
            .when(cfg!(windows), |c| c.child(title))
            .child(
                row()
                    .h(px(60.))
                    .pt_2()
                    .pb_3()
                    .px_4()
                    .gap_1()
                    .flex_none()
                    .child(self.icon("back", icons::CHEVRON_LEFT, Intent::Back, cx))
                    .child(self.icon("forward", icons::CHEVRON_RIGHT, Intent::Forward, cx))
                    .child(div().flex_1())
                    .child(
                        row()
                            .id("search")
                            .rounded_full()
                            .w(relative(0.42))
                            .max_w(px(520.))
                            .h(px(40.))
                            .bg(self.color(2))
                            .border_1()
                            .border_color(self.color(3))
                            .px_4()
                            .gap_3()
                            .child(
                                svg()
                                    .text_color(self.color(5))
                                    .data(icons::SEARCH.as_bytes())
                                    .size(px(18.)),
                            )
                            .child(self.field(
                                Target::Search,
                                if matches!(self.page, Page::Settings | Page::Profile) {
                                    self.tr("Search settings...", "設定を検索...")
                                } else {
                                    self.tr("Search...", "検索...")
                                },
                                cx,
                            ))
                            .when(
                                self.input != Target::Search || self.editor.text.is_empty(),
                                |d| d.child(self.note("Ctrl K")),
                            )
                            .when(
                                self.input == Target::Search && !self.editor.text.is_empty(),
                                |d| {
                                    d.child(
                                        row()
                                            .id("clear-search")
                                            .cursor_pointer()
                                            .on_click(cx.listener(|s, _, w, cx| {
                                                s.editor.set(String::new());
                                                s.edited(w, cx);
                                            }))
                                            .child(
                                                svg()
                                                    .data(icons::X.as_bytes())
                                                    .size(px(16.))
                                                    .text_color(self.color(5)),
                                            ),
                                    )
                                },
                            ),
                    )
                    .child(div().flex_1())
                    .child(self.profile_icon(cx))
                    .child(self.icon(
                        "theme",
                        if self.light { icons::MOON } else { icons::SUN },
                        Intent::Theme,
                        cx,
                    ))
                    .child(self.icon("settings", icons::SETTINGS, Intent::Go(Page::Settings), cx)),
            )
    }
}
impl Render for Shell {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(w.viewport_size().width);
        self.apple_frame(width);
        let root = col()
            .size_full()
            .bg(self.color(0))
            .text_color(self.color(4))
            .font_family("Geist")
            .text_size(px(14.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.editor.active || s.nav.open.is_some() {
                        s.nav.open = None;
                        s.finish_input();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(Self::drag_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::drag_end))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::drag_end));
        if self.mini {
            self.update_backdrop(cx);
            return root
                .when(self.yt_screen.active(), |r| {
                    r.child(self.yt_screen.surface())
                })
                .child(self.mini_controls(cx));
        }
        if self.page == Page::Immersive {
            let mut body = row().flex_1().justify_center().gap_8();
            if let Some(i) = self.player.current() {
                let song = &self.player.songs[i];
                body = body
                    .child(
                        col()
                            .gap_2()
                            .child(self.cover(i, (width * 0.36).min(410.)))
                            .child(self.heading(song.title.clone(), 36.))
                            .child(self.note(song.artist.clone())),
                    )
                    .child(self.lyric_lines(i, cx));
            }
            return root
                .when(self.yt_screen.active(), |r| {
                    r.child(self.yt_screen.surface())
                })
                .child(
                    self.button("close-full", Intent::Back, cx)
                        .size(px(40.))
                        .child("⌄"),
                )
                .child(body)
                .child(self.player_bar(width, cx));
        }
        let mut middle = row()
            .items_start()
            .flex_1()
            .min_h_0()
            .gap_2()
            .px_2()
            .child(self.rail(f32::from(w.viewport_size().height), cx).h_full());
        let panel_width = self.layout.tracks(width as u32).panel_column;
        if self.page == Page::Map {
            self.render_map(
                width - 88. - panel_width as f32,
                f32::from(w.viewport_size().height),
                cx,
            );
        }
        middle = middle.child(
            self.card()
                .h_full()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(self.content(width - 88. - panel_width as f32, cx)),
        );
        if let Some(panel) = self.layout.panel {
            middle = middle.child(
                self.panel(panel, cx)
                    .when(panel_width == 0, |p| p.absolute().right_2().top_0()),
            );
        }
        if let Some(i) = self.menu {
            middle = middle.child(
                self.card()
                    .absolute()
                    .right_6()
                    .top_8()
                    .p_3()
                    .w(px(208.))
                    .child(
                        self.button("new-list", Intent::Membership(i, None), cx)
                            .h(px(36.))
                            .child(self.tr("+ New Playlist", "＋ 新規プレイリスト")),
                    )
                    .children(
                        self.player
                            .db
                            .playlists()
                            .unwrap_or_default()
                            .into_iter()
                            .map(|p| {
                                self.button(
                                    ("member", p.id as usize),
                                    Intent::Membership(i, Some(p.id)),
                                    cx,
                                )
                                .h(px(34.))
                                .child(p.name)
                            }),
                    )
                    .gap_2()
                    .child(
                        self.button("queue-entry", Intent::Queue(i), cx)
                            .h(px(38.))
                            .child(self.tr("Add to queue", "キューに追加")),
                    )
                    .child(
                        self.button("like-entry", Intent::Like(i), cx)
                            .h(px(38.))
                            .child(self.tr("Liked Songs", "お気に入り")),
                    )
                    .child(
                        self.button("show-album", Intent::Go(Page::Album(i)), cx)
                            .h(px(38.))
                            .child(self.tr("Go to album", "アルバムへ")),
                    ),
            );
        }
        if let Some(n) = self.tour {
            let steps = [
                ("Welcome to EchoVault", "EchoVault へようこそ"),
                ("Add your music folders", "音楽フォルダを追加"),
                ("Enhance", "音質向上"),
                ("Browse your library", "ライブラリを見る"),
                ("Create playlists", "プレイリストを作成"),
                ("Control playback", "再生を操作"),
                ("Sound settings", "サウンド設定"),
                ("Audio engine", "オーディオエンジン"),
                ("Ready to listen", "再生の準備ができました"),
            ];
            let (en, ja) = steps[n];
            middle = middle.child(
                row()
                    .absolute()
                    .size_full()
                    .justify_center()
                    .bg(rgba(0x00000099))
                    .child(
                        self.card()
                            .w(px(380.))
                            .p_6()
                            .gap_5()
                            .child(self.note(format!("{} / 9", n + 1)))
                            .child(self.heading(self.tr(en, ja), 26.))
                            .child(
                                row()
                                    .justify_between()
                                    .child(
                                        self.button("skip", Intent::Tour(None), cx)
                                            .child(self.tr("Skip", "スキップ")),
                                    )
                                    .child(
                                        self.button("continue-tour", Intent::Tour(Some(n + 1)), cx)
                                            .bg(self.color(4))
                                            .text_color(self.color(0))
                                            .px_4()
                                            .py_2()
                                            .child(if n == 8 {
                                                self.tr("Add folder", "フォルダを追加")
                                            } else {
                                                self.tr("Next", "次へ")
                                            }),
                                    ),
                            ),
                    ),
            );
        }
        middle = middle
            .children(self.toast(cx))
            .children(self.nav_panel(cx))
            .children(self.control_popup(cx))
            .children(self.command_popup(width, cx));
        root.when_some(self.player.error.clone(), |root, error| {
            root.child(
                div()
                    .px_4()
                    .py_1()
                    .bg(self.color(2))
                    .text_color(rgb(0xe5594a))
                    .child(error),
            )
        })
        .child(self.top(cx))
        .when(self.yt_screen.active(), |r| {
            r.child(self.yt_screen.surface())
        })
        .child(middle.relative())
        .child(self.player_bar(width, cx))
    }
}
static SIGN_IN_CHECK_PASSED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn main() -> echovault_storage::Result<()> {
    let start = std::time::Instant::now();
    if std::env::args().any(|s| s == "--probe-offline") {
        let mut runtime = Runtime::new(true, None)?;
        let first = runtime.entry(0);
        let dir = tempfile::tempdir()?;
        let packaged = std::env::current_exe()?
            .parent()
            .ok_or("missing runtime directory")?
            .join(if cfg!(windows) {
                "engine/echovault-engine-win32-x64.exe"
            } else {
                "engine/echovault-engine-linux-x64"
            });
        // Debug builds share target/engine. Release probes must validate the package itself.
        let binary = if cfg!(debug_assertions) {
            &runtime.binary
        } else {
            &packaged
        };
        let engine = echovault_engine::process::Engine::start(
            binary,
            dir.path(),
            echovault_engine::process::Mode::NullOutput,
        )
        .map_err(|_| "engine offline probe failed")?;
        engine.shutdown().map_err(|_| "shutdown failed")?;
        if runtime.db.search("Still", 5, 0)?.len() != 1 || first.edition.0 != 1 {
            return Err("storage offline probe failed".into());
        }
        echovault_storage::rehearse_migration()?;
        println!("PASS offline engine, storage, migration and rollback");
        return Ok(());
    }
    let yt_ui = std::env::args().any(|s| s == "--youtube-ui-check");
    if yt_ui && !cfg!(feature = "snapshots") {
        return Err("UI checks require snapshots".into());
    }
    let probe_yt = std::env::args().any(|s| s == "--youtube-sdk-check");
    let probe_sdk = std::env::args().any(|s| s == "--apple-auth-check");
    let check_login = std::env::args().any(|s| s == "--apple-login-check");
    let preview_login = check_login || std::env::args().any(|s| s == "--apple-login-preview");
    let inspect = probe_sdk || preview_login || std::env::args().any(|s| s == "--apple-inspect");
    if probe_sdk && preview_login {
        return Err("Choose only one Apple sign-in check".into());
    }
    let fixture = yt_ui || probe_yt || inspect || std::env::args().any(|s| s == "--fixture");
    let folder = std::env::args_os()
        .skip_while(|s| s != "--folder")
        .nth(1)
        .map(Into::into);
    let dir = ipc::directory(fixture)?;
    let dir = if yt_ui {
        dir.join("youtube-ui")
    } else if probe_yt {
        dir.join("youtube-check")
    } else if check_login || probe_sdk {
        dir.join("sign-in-check")
    } else if preview_login {
        dir.join("sign-in-preview")
    } else {
        dir
    };
    if let Some(name) = std::env::args().skip_while(|s| s != "--control").nth(1) {
        println!("{}", ipc::send(&dir, ipc::Control::parse(&name)?)?);
        return Ok(());
    }
    let Some(owner) = ipc::Owner::claim(&dir)? else {
        if yt_ui || probe_yt || check_login || probe_sdk {
            return Err("Another sign-in check is running".into());
        }
        ipc::send(&dir, ipc::Control::Show)?;
        return Ok(());
    };
    let player = Runtime::new(fixture, folder)?;
    gpui_platform::application().run(move |cx: &mut App| {
        icons::register(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1140.), px(740.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                #[cfg(windows)]
                titlebar: Some(TitlebarOptions {
                    appears_transparent: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title(if preview_login {
                    "EchoVault · Apple Music · Private sign-in"
                } else if inspect {
                    "EchoVault · Apple Music · Native preview"
                } else if fixture {
                    "EchoVault · Fixture"
                } else {
                    "EchoVault"
                });
                cx.new(move |cx| {
                    if probe_yt {
                        cx.on_next_frame(window, |s: &mut Shell, w, cx| s.probe_youtube(w, cx));
                    } else if inspect {
                        window.activate_window();
                        cx.on_next_frame(window, move |s: &mut Shell, w, cx| {
                            if preview_login {
                                s.preview_login(check_login, w, cx);
                                return;
                            }
                            if probe_sdk {
                                s.probe_apple_sdk(w, cx);
                                return;
                            }
                            s.load_chart(cx);
                            apple::inspect(0, w, cx);
                        });
                    }
                    let focus = cx.focus_handle();
                    #[cfg(feature = "snapshots")]
                    if yt_ui {
                        youtube::verify(0, window, cx);
                    }
                    focus.focus(window, cx);
                    if fixture && std::env::args().any(|a| a == "--verify") {
                        verify(0, window, cx);
                    }
                    if fixture && std::env::args().any(|s| s == "--timing") {
                        measure::launch(start, window, cx);
                    }
                    if fixture && std::env::args().any(|s| s == "--frames") {
                        measure::frames(vec![], start, window, cx);
                    }
                    let mut soak = if fixture {
                        measure::Soak::from_args()
                    } else {
                        None
                    };
                    let handle = window.window_handle();
                    let mut platform = platform::Desktop::new(window);
                    cx.spawn(async move |this, cx| {
                        let mut revision = 0;
                        let mut interval = 80;
                        loop {
                            cx.background_executor()
                                .timer(Duration::from_millis(interval))
                                .await;
                            apple_web::wait_for_window(cx).await;
                            let _ = handle.update(cx, |_, w, cx| {
                                this.update(cx, |shell, cx| {
                                    if shell.countries.pending {
                                        shell.start_lookup(cx);
                                    }
                                    platform.poll(shell, w);
                                    shell.check_folders(cx);
                                    shell.youtube_tick(w, cx);
                                    if shell.page == Page::Youtube {
                                        shell.load_explore(cx);
                                    } else if let Page::YoutubeDetail(id) = shell.page {
                                        shell.load_youtube_detail(id, cx);
                                    }
                                    shell.apple_tick(w, cx);
                                    if let Some(test) = &mut soak {
                                        test.tick(shell, w);
                                    }
                                })
                            });
                            let _ = owner.poll(|command| {
                                handle
                                    .update(cx, |_, w, cx| {
                                        this.update(cx, |shell, cx| {
                                            let response = shell.dispatch(command, w);
                                            cx.notify();
                                            response
                                        })
                                        .unwrap_or("closed")
                                    })
                                    .unwrap_or("closed")
                            });
                            if this
                                .update(cx, |s: &mut Shell, cx| {
                                    let snapshot = s.player.view.latest();
                                    interval = if snapshot.phase == Phase::Stopped {
                                        250
                                    } else {
                                        80
                                    };
                                    let current = snapshot.revision;
                                    if s.expire_saved()
                                        || s.scanning.is_some()
                                        || s.home_data.expire()
                                        || current != revision
                                    {
                                        revision = current;
                                        cx.notify();
                                    }
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    })
                    .detach();
                    let setting = |key| player.db.preference(key, None).ok().flatten();
                    let tour = (player.songs.is_empty()
                        && setting("onboarding-completed:v1").is_none())
                    .then_some(0);
                    let light = setting("theme").as_deref() == Some("paper");
                    let ja = setting("locale").as_deref() == Some("ja");
                    let reduced_motion = setting("motion").as_deref() == Some("0");
                    let likes = player.liked();
                    Shell {
                        apple: Default::default(),
                        youtube: Default::default(),
                        yt_screen: Default::default(),
                        controls: Default::default(),
                        globe: Default::default(),
                        countries: countries::Countries::load(&player),
                        nav: Default::default(),
                        insights: Default::default(),
                        settings: settings::Settings::load(&player),
                        input: Target::Search,
                        home_data: home::HomeData::load(&player),
                        browse: browse::Browse::load(&player),
                        tour,
                        player,
                        focus,
                        page: if inspect { Page::Apple } else { Page::Home },
                        back: vec![],
                        forward: vec![],
                        editor: field::Editor::default(),
                        command_index: 0,
                        command_scroll: ScrollHandle::new(),
                        query: String::new(),
                        matches: vec![],
                        searching: false,
                        expanded: false,
                        search_task: None,
                        layout: Layout {
                            reduced_motion,
                            ..Default::default()
                        },
                        light,
                        ja,
                        mini: false,
                        compact: Default::default(),
                        scanning: None,
                        scan_result: None,
                        watching: false,
                        watch_after: std::time::Instant::now() + Duration::from_secs(5),
                        menu: None,
                        likes,
                        art: (0..12).map(art).collect(),
                    }
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    if (yt_ui || probe_yt || probe_sdk || check_login)
        && !SIGN_IN_CHECK_PASSED.load(std::sync::atomic::Ordering::Relaxed)
    {
        return Err("Embedded player or sign-in startup check failed".into());
    }
    Ok(())
}

fn verify(frame: usize, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window, move |s, w, cx| {
        use Intent::*;
        use Page::*;
        #[cfg(feature = "snapshots")]
        if matches!(frame, 1 | 14 | 34 | 62 | 73 | 80 | 92 | 99) {
            let image = w.render_to_image().expect("fixture scene");
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
            image.save(dir.join(format!("p10-{frame}.png"))).unwrap();
            image::imageops::thumbnail(&image, 800, 800 * image.height() / image.width())
                .save(dir.join(format!("p10-{frame}-small.png")))
                .unwrap();
        }
        match frame {
            2 => {
                assert_eq!(s.home_data.featured(), Some((1, 11)));
                s.act(Play(0), w);
            }
            5 => s.act(Queue(1), w),
            10 => s.act(Go(Library), w),
            16 => s.act(Go(Artists), w),
            22 => s.act(Go(Artist(0)), w),
            25 => s.act(Go(Album(1)), w),
            30 => {
                s.act(Go(Search), w);
                s.query = "distant".into();
                s.request_search(false, cx);
                s.query = "moon".into();
                s.request_search(false, cx);
            }
            36 => s.act(Menu(2), w),
            40 => {
                s.act(Like(2), w);
                s.act(Membership(2, None), w);
                s.act(Go(Playlist(1)), w);
                assert_eq!(s.filtered(), vec![2]);
            }
            46 => s.act(Go(Apple), w),
            52 => s.act(Go(Profile), w),
            58 => s.act(Go(Settings), w),
            64 => {
                s.act(Theme, w);
                s.act(Locale, w);
            }
            70 => s.act(Go(Songs), w),
            76 => s.act(Panel(echovault_desktop::Panel::Queue), w),
            82 => s.act(Panel(echovault_desktop::Panel::Lyrics), w),
            88 => s.act(Go(Immersive), w),
            94 => s.act(Mini, w),
            101 => {
                assert_eq!(s.player.current(), Some(0));
                assert_eq!(s.player.view.latest().queue.entries().len(), 2);
                s.act(Mini, w);
            }
            112..
                if !s.searching
                    && s.player.view.latest().phase == Phase::Playing
                    && s.player.view.latest().position.elapsed > Duration::ZERO =>
            {
                assert_eq!(s.matches, vec![2]);
                s.act(Go(Home), w);
                assert_eq!(s.home_data.featured(), Some((0, 0)));
                s.act(Shelf(1, 2), w);
                verify_shelf(0, 0, w, cx);
                cx.notify();
                return;
            }
            450 => panic!("fixture failed {:?}", s.player.view.latest().phase),
            _ => {}
        }
        cx.notify();
        verify(frame + 1, w, cx);
    });
}

fn verify_shelf(stage: u8, frame: u32, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window,move|s,w,cx|{
        let snap=s.player.view.latest();
        assert!(frame<800,"shelf stage {stage} {:?}",snap.phase);
        let current=s.player.current();
        let mut next=stage;
        match (stage,current,snap.phase){
            (0,Some(9),Phase::Playing)=>{
                assert_eq!(snap.queue.entries().len(),12);
                assert_eq!(snap.queue.entries()[0].edition.0,12);
                s.act(Intent::Shelf(1,4),w);
                next+=1;
            }
            (1,Some(7),Phase::Playing)=>{
                assert_eq!(snap.queue.entries()[0].occurrence.0,3);
                s.act(Intent::UndoQueue,w);next+=1;
            }
            (2,Some(0),Phase::Playing)=>{
                assert_eq!(snap.queue.entries().len(),2);
                s.act(Intent::Featured,w);next+=1;
            }
            (3,Some(0),Phase::Paused)=>{s.act(Intent::Featured,w);next+=1;}
            (4,Some(0),Phase::Playing)=>{
                s.act(Intent::Mute,w);
                s.act(Intent::Shuffle,w);
                s.act(Intent::Repeat,w);
                next+=1;
            }
            (5,Some(0),Phase::Playing) if snap.volume==0 && snap.queue.shuffled() && snap.queue.repeat()==echovault_core::Repeat::All=>{
                s.act(Intent::Mute,w);
                s.act(Intent::Repeat,w);
                s.act(Intent::Shuffle,w);
                s.act(Intent::Preset(1),w);
                next+=1;
            }
            (6,Some(0),Phase::Playing) if snap.volume==5000 && !snap.queue.shuffled() && snap.queue.repeat()==echovault_core::Repeat::One && snap.local_output.eq_db[0]==6=>{
                s.act(Intent::ResetEq,w);
                s.act(Intent::Repeat,w);
                s.step_time(5,w);
                next+=1;
            }
            (7,Some(0),Phase::Playing) if snap.position.elapsed.as_secs()>=5 && snap.queue.repeat()==echovault_core::Repeat::Off && snap.local_output.eq_db==[0;10]=>{
                println!("PASS mute shuffle repeat equalizer preset reset seek");
                println!("PASS Home Library Artists Album Search Apple Settings EN JA panels mini shelf reuse undo pause resume scale={}",w.scale_factor());
                s.act(Intent::Toggle,w);
                s.layout.panel=None;
                s.act(Intent::Go(Page::Library),w);
                w.resize(size(px(790.),px(630.)));
                verify_pointer(0,0,w,cx);cx.notify();return;
            }
            _=>{}
        }
        verify_shelf(next,frame+1,w,cx);
        cx.notify();
    });
}

// Exercise GPUI hit testing and bubbling without moving the desktop cursor.
fn verify_pointer(stage: u8, frame: u32, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window, move |s, w, cx| {
        let snap = s.player.view.latest();
        let width = f32::from(w.viewport_size().width);
        let seek = s.controls.seek_bounds.get();
        let volume = s.controls.volume_bounds.get();
        assert!(
            frame < 280,
            "pointer stage {stage}, width {width}, {:?}, {:?}, volume {}",
            snap.phase,
            snap.position.elapsed,
            snap.volume
        );
        let mut next = stage;
        match stage {
            0 if snap.phase == Phase::Paused
                && width <= 820.
                && seek.size.width < px(720.)
                && frame > 4 =>
            {
                probe_drag(w, cx, seek, 0.25);
                next += 1;
            }
            1 if snap.phase == Phase::Paused
                && snap.position.elapsed.as_millis().abs_diff(3000) < 40 =>
            {
                s.act(Intent::Popup(controls::Popup::Volume), w);
                next += 1;
            }
            2 if volume.size.height > px(110.) && frame > 3 => {
                capture(w, "compact");
                probe_drag(w, cx, volume, 0.36);
                next += 1;
            }
            3 if snap.volume == 3600 => {
                s.controls.open = None;
                w.resize(size(px(1280.), px(740.)));
                next += 1;
            }
            4 if width >= 1256. && volume.size.width > px(58.) && frame > 4 => {
                capture(w, "wide");
                probe_drag(w, cx, volume, 0.72);
                next += 1;
            }
            5 if snap.volume == 7200 => {
                assert_eq!(snap.phase, Phase::Paused);
                assert_eq!(s.player.current(), Some(0));
                println!("PASS GPUI drag seek 25% paused, volume 36% compact and 72% wide");
                s.act(Intent::Locale, w);
                s.act(Intent::Theme, w);
                s.act(Intent::SortMenu, w);
                verify_browse(0, 0, w, cx);
                cx.notify();
                return;
            }
            _ => {}
        }
        cx.notify();
        verify_pointer(next, if next == stage { frame + 1 } else { 0 }, w, cx);
    });
}
fn capture(_w: &mut Window, _name: &str) {
    #[cfg(feature = "snapshots")]
    {
        let image = _w.render_to_image().expect("scene");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        image::imageops::thumbnail(&image, 900, 900 * image.height() / image.width())
            .save(dir.join(format!("p10-{_name}.png")))
            .unwrap();
    }
}
fn probe_drag(w: &Window, cx: &mut App, b: Bounds<Pixels>, fraction: f32) {
    w.defer(cx, move |w, cx| {
        let start = b.center();
        let end = if b.size.width > b.size.height {
            point(b.origin.x + b.size.width * fraction, start.y)
        } else {
            point(start.x, b.origin.y + b.size.height * (1. - fraction))
        };
        let button = MouseButton::Left;
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: start,
                pressed_button: None,
                modifiers: Default::default(),
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button,
                position: start,
                click_count: 1,
                modifiers: Default::default(),
                first_mouse: false,
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: end,
                pressed_button: Some(button),
                modifiers: Default::default(),
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button,
                position: end,
                click_count: 1,
                modifiers: Default::default(),
            }),
            cx,
        );
    });
}

fn verify_browse(stage: u8, frame: u32, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window,move|s,w,cx|{
        assert!(frame<360,"browse stage {stage} {:?}",s.player.view.latest().phase);
        let mut next=stage;
        if frame>=3{
            match stage{
                0=>{
                    assert!(s.browse.menu);
                    capture(w,"album-sort");
                    s.act(Intent::Sort(1),w);
                    assert_eq!(s.player.db.preference("libraryAlbumSort",None).unwrap().as_deref(),Some("az"));
                    s.act(Intent::Go(Page::Artists),w);
                    next+=1;
                }
                1=>{
                    capture(w,"artists");
                    s.act(Intent::Sort(2),w);
                    s.act(Intent::Go(Page::Artist(0)),w);
                    assert_eq!(s.filtered(),[6,0]);
                    next+=1;
                }
                2=>{
                    capture(w,"artist");
                    s.act(Intent::PlayGroup(s.page,false),w);
                    next+=1;
                }
                3 if s.player.current()==Some(6) && s.player.view.latest().phase==Phase::Playing=>{
                    assert_eq!(s.player.view.latest().queue.entries().len(),2);
                    s.act(Intent::PlayRow(1),w);
                    next+=1;
                }
                4 if s.player.current()==Some(0) && s.player.view.latest().phase==Phase::Playing=>{
                    assert_eq!(s.player.view.latest().queue.entries().len(),2);
                    s.act(Intent::Go(Page::Album(1)),w);
                    next+=1;
                }
                5=>{
                    capture(w,"album");
                    s.act(Intent::PlayGroup(s.page,true),w);
                    next+=1;
                }
                6 if s.player.current()==Some(1) && s.player.view.latest().phase==Phase::Playing && s.player.view.latest().queue.shuffled()=>{
                    assert_eq!(s.player.view.latest().queue.entries().len(),1);
                    println!("PASS Library sorting, artist list, detail, track selection and album shuffle");
                    search::verify(0,0,w,cx);cx.notify();
                    return;
                }
                _=>{}
            }
        }
        cx.notify();
        verify_browse(next,if next==stage{frame+1}else{0},w,cx);
    });
}
