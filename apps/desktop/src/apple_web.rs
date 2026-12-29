//! Dedicated Apple sign-in surface only. No browsing, playback, IPC or cookie reads.
use gpui::{Div, Window};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready,
    Blocked,
    Failed,
}

// WebView2 initialization pumps the Windows message queue. GPUI foreground tasks
// that wake during this call must defer updates until the current borrow ends.
thread_local! {
    static CREATING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub async fn wait_for_window(cx: &gpui::AsyncApp) {
    while CREATING.get() {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use gpui::{Bounds, Pixels, canvas, div, prelude::*};
    use std::{cell::Cell, rc::Rc};
    use wry::{
        NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder,
        WebViewBuilderExtWindows,
    };

    fn allowed(address: &str) -> bool {
        let Ok(url) = url::Url::parse(address) else {
            return false;
        };
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && match url.host_str() {
                Some("music.apple.com") => {
                    url.path().trim_end_matches('/') == "/login"
                        && url.query().is_none()
                        && url.fragment().is_none()
                }
                Some("idmsa.apple.com" | "appleid.apple.com") => {
                    url.path().starts_with("/appleauth/") || url.path().starts_with("/auth/")
                }
                _ => false,
            }
    }
    const SIGN_IN: &str = "https://music.apple.com/login";

    pub struct SignIn {
        view: Rc<WebView>,
        _context: WebContext,
        status: Rc<Cell<Status>>,
        visible: Rc<Cell<bool>>,
        bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    }
    impl SignIn {
        pub fn open(window: &Window, root: &Path, preview: bool) -> Option<Self> {
            let folder = root.join("AppleSignIn");
            if !folder.is_absolute() || folder.is_symlink() {
                return None;
            }
            std::fs::create_dir_all(&folder).ok()?;
            let mut context = WebContext::new(Some(folder));
            let status = Rc::new(Cell::new(Status::Loading));
            let nav = status.clone();
            let loaded = status.clone();
            let popup = status.clone();
            if CREATING.replace(true) {
                return None;
            }
            let view = WebViewBuilder::new_with_web_context(&mut context)
                // Use WebView2 security defaults, overriding Wry's feature switches.
                .with_additional_browser_args("")
                .with_incognito(true)
                .with_visible(false)
                .with_devtools(false)
                .with_autoplay(false)
                .with_browser_extensions_enabled(false)
                .with_navigation_handler(move |url| {
                    let ok = allowed(&url);
                    nav.set(if ok { Status::Loading } else { Status::Blocked });
                    ok
                })
                .with_new_window_req_handler(move |_, _| {
                    popup.set(Status::Blocked);
                    NewWindowResponse::Deny
                })
                .with_download_started_handler(|_, _| false)
                .with_on_page_load_handler(move |event, url| {
                    if matches!(event, PageLoadEvent::Finished) && loaded.get() == Status::Loading {
                        let trusted = allowed(&url);
                        loaded.set(if trusted {
                            Status::Ready
                        } else {
                            Status::Failed
                        });
                        if preview {
                            println!(
                                "Apple child navigation finished, approved origin = {trusted}"
                            );
                        }
                    }
                })
                .with_url(SIGN_IN)
                .build_as_child(window);
            CREATING.set(false);
            let view = view
                .map_err(|_| {
                    if preview {
                        eprintln!("WebView2 child initialization failed");
                    }
                })
                .ok()?;
            Some(Self {
                view: Rc::new(view),
                _context: context,
                status,
                visible: Default::default(),
                bounds: Default::default(),
            })
        }
        pub fn status(&self) -> Status {
            self.status.get()
        }
        pub fn reload(&self) {
            self.status.set(Status::Loading);
            if self.view.reload().is_err() {
                self.status.set(Status::Failed);
            }
        }
        pub fn hide(&self) {
            if self.visible.replace(false) {
                let _ = self.view.set_visible(false);
            }
        }
        pub fn surface(&self) -> Div {
            let view = self.view.clone();
            let area = self.bounds.clone();
            let visible = self.visible.clone();
            let status = self.status.clone();
            div().flex_1().min_h_0().w_full().child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        let origin = bounds.origin;
                        let size = bounds.size;
                        if area.get() != Some(bounds) {
                            let rect = wry::Rect {
                                position: wry::dpi::LogicalPosition::new(
                                    f32::from(origin.x),
                                    f32::from(origin.y),
                                )
                                .into(),
                                size: wry::dpi::LogicalSize::new(
                                    f32::from(size.width),
                                    f32::from(size.height),
                                )
                                .into(),
                            };
                            if view.set_bounds(rect).is_err() {
                                status.set(Status::Failed);
                                return;
                            }
                            area.set(Some(bounds));
                        }
                        if !visible.get() {
                            if view.set_visible(true).is_err() {
                                status.set(Status::Failed);
                                return;
                            }
                            visible.set(true);
                        }
                    },
                )
                .size_full(),
            )
        }
    }

    #[test]
    fn only_official_top_level_destinations() {
        assert!(allowed(SIGN_IN));
        assert!(allowed("https://idmsa.apple.com/appleauth/auth/signin"));
        assert!(!allowed("https://music.apple.com/us/new"));
        assert!(!allowed("https://music.apple.com/login?next=other"));
        assert!(!allowed("https://music.apple.com/us/album/title/1?i=2"));
        for value in [
            "http://music.apple.com",
            "https://music.apple.com.evil.invalid",
            "https://other@music.apple.com",
            "https://music.apple.com:8443",
            "file:///tmp/a",
            "data:text/plain,hi",
            "itms://music.apple.com",
        ] {
            assert!(!allowed(value), "{value}");
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    pub struct SignIn;
    impl SignIn {
        pub fn open(_: &Window, _: &Path, _: bool) -> Option<Self> {
            None
        }
        pub fn status(&self) -> Status {
            Status::Failed
        }
        pub fn surface(&self) -> Div {
            gpui::div()
        }
        pub fn hide(&self) {}
        pub fn reload(&self) {}
    }
}
pub use platform::SignIn;
