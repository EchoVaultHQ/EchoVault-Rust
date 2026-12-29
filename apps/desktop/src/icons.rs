//! Lucide Static 1.91.0, original vector artwork.
use gpui::App;
use std::borrow::Cow;

pub fn register(cx: &App) {
    let fonts: &[&'static [u8]] = &[
        include_bytes!("../assets/Geist-Regular.ttf"),
        include_bytes!("../assets/Geist-Medium.ttf"),
        include_bytes!("../assets/Geist-SemiBold.ttf"),
        include_bytes!("../assets/Geist-Bold.ttf"),
        include_bytes!("../assets/GeistMono-Regular.ttf"),
    ];
    if cx
        .text_system()
        .add_fonts(fonts.iter().copied().map(Cow::Borrowed).collect())
        .is_err()
    {
        eprintln!("Could not load bundled fonts");
    }
}

pub const HOUSE: &str = include_str!("../assets/icons/house.svg");
pub const MUSIC: &str = include_str!("../assets/icons/music.svg");
pub const MUSIC_2: &str = include_str!("../assets/icons/music-2.svg");
pub const LIBRARY: &str = include_str!("../assets/icons/library.svg");
pub const USER: &str = include_str!("../assets/icons/user.svg");
pub const SPARKLES: &str = include_str!("../assets/icons/sparkles.svg");
pub const FOLDER_COG: &str = include_str!("../assets/icons/folder-cog.svg");
pub const HEART: &str = include_str!("../assets/icons/heart.svg");
pub const LIST_MUSIC: &str = include_str!("../assets/icons/list-music.svg");
pub const CHEVRON_LEFT: &str = include_str!("../assets/icons/chevron-left.svg");
pub const CHEVRON_RIGHT: &str = include_str!("../assets/icons/chevron-right.svg");
pub const SEARCH: &str = include_str!("../assets/icons/search.svg");
pub const SETTINGS: &str = include_str!("../assets/icons/settings.svg");
pub const SUN: &str = include_str!("../assets/icons/sun.svg");
pub const MOON: &str = include_str!("../assets/icons/moon.svg");
pub const SHUFFLE: &str = include_str!("../assets/icons/shuffle.svg");
pub const REPEAT: &str = include_str!("../assets/icons/repeat.svg");
pub const REPEAT_1: &str = include_str!("../assets/icons/repeat-1.svg");
pub const PLAY: &str = include_str!("../assets/icons/play.svg");
pub const PAUSE: &str = include_str!("../assets/icons/pause.svg");
pub const SKIP_BACK: &str = include_str!("../assets/icons/skip-back.svg");
pub const SKIP_FORWARD: &str = include_str!("../assets/icons/skip-forward.svg");
pub const VOLUME_2: &str = include_str!("../assets/icons/volume-2.svg");
pub const VOLUME_X: &str = include_str!("../assets/icons/volume-x.svg");
pub const CAPTIONS: &str = include_str!("../assets/icons/captions.svg");
pub const ELLIPSIS: &str = include_str!("../assets/icons/ellipsis.svg");
pub const PICTURE_IN_PICTURE_2: &str = include_str!("../assets/icons/picture-in-picture-2.svg");
pub const MAXIMIZE: &str = include_str!("../assets/icons/maximize.svg");
pub const SLIDERS_HORIZONTAL: &str = include_str!("../assets/icons/sliders-horizontal.svg");
pub const X: &str = include_str!("../assets/icons/x.svg");
pub const MINUS: &str = include_str!("../assets/icons/minus.svg");
pub const SQUARE: &str = include_str!("../assets/icons/square.svg");
pub const CABLE: &str = include_str!("../assets/icons/cable.svg");
pub const SLIDERS_VERTICAL: &str = include_str!("../assets/icons/sliders-vertical.svg");
pub const PALETTE: &str = include_str!("../assets/icons/palette.svg");
pub const CIRCLE_PLAY: &str = include_str!("../assets/icons/circle-play.svg");
pub const LINK: &str = include_str!("../assets/icons/link.svg");
pub const KEYBOARD: &str = include_str!("../assets/icons/keyboard.svg");
pub const INFO: &str = include_str!("../assets/icons/info.svg");
pub const CIRCLE_USER: &str = include_str!("../assets/icons/circle-user.svg");
pub const GLOBE: &str = include_str!("../assets/icons/globe.svg");
pub const CHART_PIE: &str = include_str!("../assets/icons/chart-pie.svg");
pub const HARD_DRIVE: &str = include_str!("../assets/icons/hard-drive.svg");
pub const PLUS: &str = include_str!("../assets/icons/plus.svg");
