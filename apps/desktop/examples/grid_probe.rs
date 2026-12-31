#![forbid(unsafe_code)]

use echovault_desktop::fixture::{Library, PANEL_WIDTH, album};
use echovault_domain::Source;
use gpui::{prelude::*, *};

#[path = "grid_probe/covers.rs"]
mod covers;
#[path = "grid_probe/verify.rs"]
mod verify;

#[path = "grid_probe/simulation.rs"]
mod simulation;

struct Shell {
    simulation: simulation::Simulation,
    covers: covers::Covers,
    used: std::collections::HashSet<usize>,
    library: Library,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    columns: usize,
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::Local => "Local",
        Source::AppleMusic => "Apple Music",
        Source::YouTube => "YouTube Music",
    }
}

impl Shell {
    fn reveal(&self, window: &Window) {
        if self.library.selected().is_some() {
            let grid = self
                .library
                .layout(f32::from(window.viewport_size().width) as usize);
            self.scroll
                .scroll_to_item(self.library.cursor_row(grid), ScrollStrategy::Nearest);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mut query = self.library.query().to_owned();
        let columns = self.columns as isize;
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        match key.key.as_str() {
            "enter" => {
                if let Some(id) = self.library.selected() {
                    self.simulation.play(id);
                }
            }
            "f8" => self.simulation.toggle(),
            "left" => self.library.step(-1),
            "right" => self.library.step(1),
            "up" => self.library.step(-columns),
            "down" => self.library.step(columns),
            "home" => self.library.select(0),
            "end" => self.library.select(usize::MAX),
            "tab" => self.library.panel = !self.library.panel,
            "escape" => self.library.search(String::new()),
            "backspace" => {
                query.pop();
                self.library.search(query);
            }
            _ => {
                let Some(text) = &key.key_char else { return };
                if text.chars().any(char::is_control) || query.chars().count() >= 48 {
                    return;
                }
                query.push_str(text);
                self.library.search(query);
            }
        }
        self.reveal(window);
        cx.notify();
    }

    fn tile(
        &mut self,
        side: u32,
        index: usize,
        id: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (title, source) = album(id);
        let active = self.library.selected() == Some(id);
        self.used.insert(id);
        let cover = self.covers.get(id, side);
        div()
            .id(index)
            .flex_1()
            .min_w_0()
            .mx_1()
            .p_2()
            .rounded_lg()
            .border_1()
            .border_color(rgb(if active { 0xa6e9ca } else { 0x252831 }))
            .bg(rgb(if active { 0x203330 } else { 0x1b1e26 }))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.library.select(index);
                cx.notify();
            }))
            .child(img(cover).size(px(100.)).rounded_md())
            .child(div().mt_2().truncate().child(title))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0xbac2cf))
                    .child(source_name(source)),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let grid = self
            .library
            .layout(f32::from(window.viewport_size().width) as usize);
        if self.columns != grid.columns {
            self.columns = grid.columns;
            self.reveal(window);
        }
        let side = covers::pixel_size(window.scale_factor());
        self.used.clear();
        cx.on_next_frame(window, move |this, window, _| {
            this.covers.retain(
                |id, pixels| this.used.contains(&id) && pixels == side,
                window,
            );
        });
        let current = self.library.selected().map(album);
        let title = current
            .as_ref()
            .map(|(title, _)| title.clone())
            .unwrap_or_else(|| "No selection".into());
        let query = if self.library.query().is_empty() {
            "Type to filter albums".to_string()
        } else {
            self.library.query().to_owned()
        };
        let mint = rgb(0xa6e9ca);
        let muted = rgb(0xa5afc2);
        let row_width = window.viewport_size().width
            - px(if grid.panel { PANEL_WIDTH as f32 } else { 0. })
            - px(32.);
        let rows = self.library.count().div_ceil(grid.columns);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x11141a))
            .text_color(rgb(0xf3f5fa))
            .text_sm()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .p_4()
                    .child(div().text_xl().text_color(mint).child("EchoVault"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .rounded_md()
                            .px_3()
                            .py_2()
                            .bg(rgb(0x242934))
                            .child(query),
                    )
                    .child(
                        div()
                            .id("panel")
                            .cursor_pointer()
                            .text_color(mint)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.library.panel = !this.library.panel;
                                cx.notify();
                            }))
                            .child(if grid.panel {
                                "Hide details"
                            } else {
                                "Details"
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_4()
                            .flex()
                            .flex_col()
                            .child(div().p_2().text_color(muted).child(format!(
                                "ALBUMS    {}     /     SYNTHETIC FIXTURES",
                                self.library.count()
                            )))
                            .when(rows == 0, |view| {
                                view.child("No albums found. Press Esc to clear.")
                            })
                            .when(rows > 0, |view| {
                                view.child(
                                    uniform_list(
                                        "albums",
                                        rows,
                                        cx.processor(
                                            move |this, range: std::ops::Range<usize>, _, cx| {
                                                range
                                                    .map(|row| {
                                                        let visible = this
                                                            .library
                                                            .visible(row..row + 1, grid)
                                                            .collect::<Vec<_>>();
                                                        let cards = visible
                                                            .into_iter()
                                                            .map(|(i, id)| {
                                                                this.tile(side, i, id, cx)
                                                            })
                                                            .collect::<Vec<_>>();
                                                        let missing = grid.columns - cards.len();
                                                        div()
                                                            .flex()
                                                            .w(row_width)
                                                            .h(px(184.))
                                                            .py_1()
                                                            .children(cards)
                                                            .children((0..missing).map(|_| {
                                                                div()
                                                                    .flex_1()
                                                                    .mx_1()
                                                                    .p_2()
                                                                    .border_1()
                                                                    .border_color(
                                                                        transparent_black(),
                                                                    )
                                                            }))
                                                    })
                                                    .collect()
                                            },
                                        ),
                                    )
                                    .track_scroll(&self.scroll)
                                    .flex_1()
                                    .min_h_0(),
                                )
                            }),
                    )
                    .when(grid.panel, |view| {
                        view.child(
                            div()
                                .w(px(PANEL_WIDTH as f32))
                                .p_5()
                                .bg(rgb(0x191d25))
                                .child(div().text_color(muted).child("SELECTION"))
                                .child(div().mt_3().text_lg().child(title.clone()))
                                .children(current.map(|(_, source)| {
                                    div().text_color(mint).child(source_name(source))
                                }))
                                .child(div().mt_8().text_color(muted).child("PLAYBACK STATUS"))
                                .children([Source::Local, Source::AppleMusic].map(|source| {
                                    div().mt_3().child(source_name(source)).child(
                                        div().text_xs().text_color(muted).child(
                                            match source.initial().playback {
                                                echovault_domain::Capability::Unavailable(
                                                    echovault_domain::Reason::MissingRenderer,
                                                ) => "Engine unavailable",
                                                _ => "Native playback unverified",
                                            },
                                        ),
                                    )
                                }))
                                .child(div().mt_8().text_color(muted).child("Arrow keys to browse"))
                                .child("Tab toggles details")
                                .child("Esc clears search"),
                        )
                    }),
            )
            .child(
                div()
                    .p_4()
                    .flex()
                    .justify_between()
                    .bg(rgb(0x242934))
                    .child("Enter to simulate · F8 pause/resume")
                    .child(div().text_color(muted).child(self.simulation.status())),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1080.), px(720.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(480.), px(360.))),
                ..Default::default()
            },
            |window, cx| {
                window.set_window_title("EchoVault · Fixture library");
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window, cx);
                    if std::env::args().any(|s| s == "--verify") {
                        verify::start(window, cx);
                    }
                    Shell {
                        simulation: Default::default(),
                        covers: covers::Covers::default(),
                        used: Default::default(),
                        library: Library::default(),
                        scroll: UniformListScrollHandle::new(),
                        focus,
                        columns: 0,
                    }
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
