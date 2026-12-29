//! Dedicated Apple sign-in surface only. Accept the MusicKit grant only from the local module. No cookie access.
use gpui::{Div, Window};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready,
    Checked,
    Denied,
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
    use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

    use echovault_apple_music::library::Credentials;
    use std::{borrow::Cow, cell::RefCell};
    const SIGN_IN: &str = "https://evlogin.localhost/index.html";
    #[cfg(musickit_login)]
    const BINDINGS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/echovault_apple_login.js"));
    #[cfg(musickit_login)]
    const MODULE: &[u8] =
        include_bytes!(concat!(env!("OUT_DIR"), "/echovault_apple_login_bg.wasm"));
    #[cfg(not(musickit_login))]
    const BINDINGS: &[u8] = &[];
    #[cfg(not(musickit_login))]
    const MODULE: &[u8] = &[];

    fn popup_allowed(address: &str) -> bool {
        let Ok(url) = url::Url::parse(address) else {
            return false;
        };
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && matches!(
                url.host_str(),
                Some("authorize.music.apple.com" | "idmsa.apple.com" | "appleid.apple.com")
            )
    }

    fn resource(uri: &wry::http::Uri, developer: &str) -> wry::http::Response<Cow<'static, [u8]>> {
        use wry::http::Response;
        let mut builder=Response::builder().header("Cache-Control","no-store").header("Referrer-Policy","no-referrer")
          .header("X-Content-Type-Options","nosniff").header("Content-Security-Policy",
           "default-src 'none'; script-src 'self' 'wasm-unsafe-eval' https://js-cdn.music.apple.com; style-src 'unsafe-inline' https://js-cdn.music.apple.com; connect-src 'self' https://*.apple.com; img-src data: https://*.mzstatic.com; frame-src https://*.apple.com; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
        let path = if uri.host() == Some("localhost") && uri.query().is_none() {
            uri.path()
        } else {
            ""
        };
        let (mime, body): (&str, Cow<'static, [u8]>) = match path {
            "/index.html" => {
                // Only the strictly validated public developer JWT goes into this isolated document.
                let html = format!(
                    r#"<!doctype html><html lang="en" data-config="{developer}"><meta charset="utf-8"><title>EchoVault · Apple Music</title>
                    <body style="background:#151515;color:white;font:16px system-ui;text-align:center;padding:8vh">
                    <h2>Connect Apple Music</h2><p>Allow EchoVault to read your library. Sign in with Apple in the authorization window.</p>
                    <button id="authorize" style="background:#fa3158;color:white;border:0;border-radius:22px;padding:12px 20px;font:inherit" disabled>Continue with Apple Music</button>
                    <script src="https://js-cdn.music.apple.com/musickit/v3/musickit.js"></script>
                    <script type="module" src="/echovault_apple_login.js"></script></body></html>"#
                );
                ("text/html; charset=utf-8", Cow::Owned(html.into_bytes()))
            }
            "/echovault_apple_login.js" => ("text/javascript", Cow::Borrowed(BINDINGS)),
            "/echovault_apple_login_bg.wasm" => ("application/wasm", Cow::Borrowed(MODULE)),
            _ => {
                builder = builder.status(404);
                ("text/plain", Cow::Borrowed(&[]))
            }
        };
        builder
            .header("Content-Type", mime)
            .body(body)
            .expect("static response headers")
    }

    pub struct SignIn {
        view: Rc<WebView>,
        _context: WebContext,
        status: Rc<Cell<Status>>,
        result: Rc<RefCell<Option<String>>>,
        visible: Rc<Cell<bool>>,
        bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
        started: Cell<std::time::Instant>,
    }
    impl SignIn {
        pub fn open(window: &Window, root: &Path, developer: Option<String>) -> Option<Self> {
            let probe = developer.is_none();
            let token = developer.unwrap_or_default();
            if !cfg!(musickit_login) || (!probe && !Credentials::developer_valid(&token)) {
                return None;
            }
            let folder = root.join("MusicKitAuth");
            if !folder.is_absolute() || folder.is_symlink() {
                return None;
            }
            std::fs::create_dir_all(&folder).ok()?;
            let mut context = WebContext::new(Some(folder));
            let status = Rc::new(Cell::new(Status::Loading));
            let popup = status.clone();
            let current = status.clone();
            let result = Rc::new(RefCell::new(None));
            let inbox = result.clone();
            if CREATING.replace(true) {
                return None;
            }
            let view = WebViewBuilder::new_with_web_context(&mut context)
                .with_additional_browser_args("")
                .with_incognito(true)
                .with_visible(false)
                .with_devtools(false)
                .with_autoplay(false)
                .with_browser_extensions_enabled(false)
                .with_https_scheme(true)
                .with_custom_protocol("evlogin".into(), move |_, request| {
                    let response = resource(request.uri(), &token);
                    if probe {
                        println!("SDK probe · {} {}", request.uri().path(), response.status());
                    }
                    response
                })
                .with_navigation_handler(move |address| {
                    if probe {
                        println!("SDK document navigation allowed: {}", address == SIGN_IN);
                    }
                    address == SIGN_IN
                })
                .with_new_window_req_handler(move |address, _| {
                    if !probe && popup_allowed(&address) {
                        NewWindowResponse::Allow
                    } else {
                        popup.set(Status::Blocked);
                        NewWindowResponse::Deny
                    }
                })
                .with_download_started_handler(|_, _| false)
                .with_ipc_handler(move |msg| {
                    if probe {
                        println!(
                            "SDK bridge reached, expected origin: {}",
                            msg.uri() == SIGN_IN
                        );
                    }
                    if msg.uri() != SIGN_IN {
                        return;
                    }
                    let body = msg.into_body();
                    match body.as_str() {
                        "sdk-tested" if probe => current.set(Status::Checked),
                        "ready" if !probe => current.set(Status::Ready),
                        "denied" => current.set(Status::Denied),
                        grant
                            if !probe
                                && matches!(current.get(), Status::Ready | Status::Denied)
                                && grant.starts_with("grant:") =>
                        {
                            let value = &grant["grant:".len()..];
                            if Credentials::user_valid(value) {
                                *inbox.borrow_mut() = Some(value.to_owned());
                            } else {
                                current.set(Status::Failed);
                            }
                        }
                        _ => current.set(Status::Failed),
                    }
                })
                .with_url(SIGN_IN)
                .build_as_child(window);
            CREATING.set(false);
            Some(Self {
                view: Rc::new(view.ok()?),
                _context: context,
                status,
                result,
                visible: Default::default(),
                bounds: Default::default(),
                started: Cell::new(std::time::Instant::now()),
            })
        }
        pub fn take_grant(&self) -> Option<String> {
            self.result.borrow_mut().take()
        }
        pub fn status(&self) -> Status {
            if self.status.get() == Status::Loading && self.started.get().elapsed().as_secs() > 30 {
                return Status::Failed;
            }
            self.status.get()
        }
        pub fn reload(&self) {
            self.started.set(std::time::Instant::now());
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
    fn login_isolated_from_general_browsing() {
        assert!(popup_allowed("https://authorize.music.apple.com/"));
        for url in [
            "http://authorize.music.apple.com/",
            "https://other@idmsa.apple.com/",
            "https://music.apple.com/us/new",
            "https://authorize.music.apple.com.other.invalid",
            "file:///tmp/login",
        ] {
            assert!(!popup_allowed(url));
        }
        assert_eq!(
            resource(&"evlogin://localhost/index.html".parse().unwrap(), "").status(),
            200
        );
        assert_eq!(
            resource(&"evlogin://other/index.html".parse().unwrap(), "").status(),
            404
        );
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    pub struct SignIn;
    impl SignIn {
        pub fn open(_: &Window, _: &Path, _: Option<String>) -> Option<Self> {
            None
        }
        pub fn take_grant(&self) -> Option<String> {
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
