#![forbid(unsafe_code)]

/// Synthetic data for the GPUI feasibility example and its headless tests.
pub mod fixture;

// Pinned src/frontend/App.vue shellVars and store/layout.js.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    NowPlaying,
    Queue,
    Lyrics,
}

#[derive(Debug, Default)]
pub struct Layout {
    pub panel: Option<Panel>,
    pub reduced_motion: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ShellTracks {
    pub navigation: u32,
    pub panel_column: u32,
    pub overlay: u32,
    pub transition_ms: u32,
}

impl Layout {
    pub fn toggle(&mut self, panel: Panel) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
    }

    pub fn tracks(&self, viewport_width: u32) -> ShellTracks {
        let overlay = viewport_width <= 900;
        let open = self.panel.is_some();
        ShellTracks {
            navigation: 64 + 8,
            panel_column: if open && !overlay { 380 + 8 } else { 0 },
            overlay: if open && overlay { 380 } else { 0 },
            transition_ms: if self.reduced_motion { 0 } else { 420 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_replace_queue_and_close_without_reopening_it() {
        let mut layout = Layout::default();
        assert_eq!(layout.panel, None);
        layout.toggle(Panel::Queue);
        layout.toggle(Panel::Lyrics);
        assert_eq!(layout.panel, Some(Panel::Lyrics));
        layout.toggle(Panel::Lyrics);
        assert_eq!(layout.panel, None);
        assert_eq!(layout.tracks(1080).panel_column, 0);
    }

    #[test]
    fn at_900_logical_pixels_the_panel_overlays_content() {
        let mut layout = Layout::default();
        layout.toggle(Panel::NowPlaying);
        assert_eq!(
            layout.tracks(901),
            ShellTracks {
                navigation: 72,
                panel_column: 388,
                overlay: 0,
                transition_ms: 420
            }
        );
        layout.reduced_motion = true;
        assert_eq!(
            layout.tracks(900),
            ShellTracks {
                navigation: 72,
                panel_column: 0,
                overlay: 380,
                transition_ms: 0
            }
        );
    }
}
#[cfg(feature = "desktop")]
pub mod services;
