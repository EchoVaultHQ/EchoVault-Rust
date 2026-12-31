use super::*;
use souvlaki::{
    MediaControlEvent as Event, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
    PlatformConfig,
};
use std::sync::mpsc::{self, Receiver};
#[cfg(windows)]
fn tray() -> Option<tray_icon::TrayIcon> {
    use tray_icon::{
        Icon, TrayIconBuilder,
        menu::{Menu, MenuItem},
    };
    let menu = Menu::new();
    for (id, title) in [
        ("toggle-play", "Play / Pause"),
        ("next", "Next"),
        ("previous", "Previous"),
        ("toggle-shuffle", "Shuffle"),
        ("volume-up", "Volume Up"),
        ("volume-down", "Volume Down"),
        ("show", "Show EchoVault"),
        ("quit", "Quit"),
    ] {
        menu.append(&MenuItem::with_id(id, title, true, None))
            .ok()?;
    }
    let mut rgba = vec![];
    for y in 0i32..32 {
        for x in 0i32..32 {
            let on = (x - 16).pow(2) + (y - 16).pow(2) < 240;
            let v = if (x - 4).rem_euclid(5) < 3 && (y - 16).abs() <= 12 - (x - 16).abs() / 2 {
                238
            } else {
                16
            };
            rgba.extend([v, v, v, if on { 255 } else { 0 }]);
        }
    }
    TrayIconBuilder::new()
        .with_icon(Icon::from_rgba(rgba, 32, 32).ok()?)
        .with_tooltip("EchoVault")
        .with_menu(Box::new(menu))
        .build()
        .ok()
}

pub struct Desktop {
    media: Option<MediaControls>,
    events: Receiver<Event>,
    #[cfg(windows)]
    tray: Option<tray_icon::TrayIcon>,
    last: Option<(u64, Phase, u64)>,
}
impl Desktop {
    pub fn new(_w: &Window) -> Self {
        #[cfg(windows)]
        let hwnd = match raw_window_handle::HasWindowHandle::window_handle(_w)
            .ok()
            .map(|h| h.as_raw())
        {
            Some(raw_window_handle::RawWindowHandle::Win32(h)) => Some(h.hwnd.get() as *mut _),
            _ => None,
        };
        #[cfg(not(windows))]
        let hwnd = None;
        let (tx, events) = mpsc::sync_channel(32);
        let media = MediaControls::new(PlatformConfig {
            display_name: "EchoVault",
            dbus_name: "EchoVault3",
            hwnd,
        })
        .ok()
        .and_then(|mut m| {
            m.attach(move |event| {
                let _ = tx.try_send(event);
            })
            .ok()?;
            Some(m)
        });
        #[cfg(windows)]
        let tray = tray();
        if std::env::args().any(|s| s == "--verify") {
            println!("OS media attached={}", media.is_some());
            #[cfg(windows)]
            println!("Windows tray attached={}", tray.is_some());
        }
        Self {
            media,
            events,
            #[cfg(windows)]
            tray,
            last: None,
        }
    }
    pub fn poll(&mut self, shell: &mut Shell, w: &mut Window) {
        #[cfg(windows)]
        while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
            let id = event.id.as_ref();
            if id == "quit" {
                w.remove_window();
                return;
            }
            if let Ok(cmd) = ipc::Control::parse(id) {
                shell.dispatch(cmd, w);
            }
        }
        for ev in self.events.try_iter().take(32) {
            let phase = shell.player.view.latest().phase;
            match ev {
                Event::Play if matches!(phase, Phase::Stopped | Phase::Paused) => {
                    shell.act(Intent::Toggle, w)
                }
                Event::Pause if phase == Phase::Playing => shell.act(Intent::Toggle, w),
                Event::Toggle => shell.act(Intent::Toggle, w),
                Event::Next => shell.act(Intent::Next, w),
                Event::Previous => shell.act(Intent::Previous, w),
                Event::Stop => shell.player.send(Command::Stop),
                Event::Raise => w.activate_window(),
                Event::Quit => {
                    w.remove_window();
                    return;
                }
                Event::SetVolume(level) if level.is_finite() => {
                    shell.act(Intent::Volume((level.clamp(0., 1.) * 10000.) as u16), w)
                }
                Event::SetPosition(MediaPosition(t)) => {
                    shell.player.send(Command::Control(Operation::Seek(t)))
                }
                _ => {}
            }
        }
        let snap = shell.player.view.latest();
        let key = (
            snap.entry.as_ref().map_or(0, |e| e.occurrence.0),
            snap.phase,
            snap.position.elapsed.as_secs(),
        );
        if self.last == Some(key) {
            return;
        }
        let changed = self.last.is_none_or(|k| k.0 != key.0);
        self.last = Some(key);
        if changed {
            let current = shell.player.current().map(|i| &shell.player.songs[i]);
            let apple = shell.player.current_catalog();
            #[cfg(windows)]
            if let Some(tray) = &self.tray {
                let _ = tray.set_tooltip(Some(
                    current
                        .map(|s| s.title.as_str())
                        .or_else(|| apple.map(|s| s.title.as_str()))
                        .unwrap_or("EchoVault"),
                ));
            }
            if let Some(media) = &mut self.media {
                let _ = media.set_metadata(
                    current
                        .map(|s| MediaMetadata {
                            title: Some(&s.title),
                            artist: Some(&s.artist),
                            album: Some(&s.album),
                            duration: Duration::try_from_secs_f64(s.duration).ok(),
                            cover_url: None,
                        })
                        .or_else(|| {
                            apple.map(|s| MediaMetadata {
                                title: Some(&s.title),
                                artist: Some(&s.artist),
                                album: None,
                                duration: None,
                                cover_url: None,
                            })
                        })
                        .unwrap_or_default(),
                );
            }
        }
        if let Some(media) = &mut self.media {
            let progress = Some(MediaPosition(snap.position.elapsed));
            let _ = media.set_playback(match snap.phase {
                Phase::Playing => MediaPlayback::Playing { progress },
                Phase::Paused | Phase::Seeking => MediaPlayback::Paused { progress },
                _ => MediaPlayback::Stopped,
            });
        }
    }
}
