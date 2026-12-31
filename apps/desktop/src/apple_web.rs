//! Dedicated Apple sign-in surface only. Accept the MusicKit grant only from the local module. No cookie access.
use gpui::{Div, Window};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready,
    WebReady,
    Checked,
    Denied,
    Blocked,
    Failed,
}

// WebView2 initialization pumps the Windows message queue. GPUI foreground tasks
// that wake during this call must defer updates until the current borrow ends.
thread_local! {
    pub(super) static CREATING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
    const APPLE_LOGIN: &str = "https://music.apple.com/login";

    // Apple redirects /login to /{storefront}/login. Only allow the sign-in
    // document and Apple account challenges, never arbitrary catalog pages.
    fn web_login_allowed(address: &str) -> bool {
        let Ok(url) = url::Url::parse(address) else {
            return false;
        };
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return false;
        }
        match url.host_str() {
            Some("music.apple.com") => {
                let path = url.path().strip_suffix('/').unwrap_or(url.path());
                let login = path == "/login"
                    || path
                        .strip_prefix('/')
                        .and_then(|s| s.strip_suffix("/login"))
                        .is_some_and(|region| {
                            region.len() == 2 && region.bytes().all(|b| b.is_ascii_lowercase())
                        });
                login
                    && url.fragment().is_none()
                    && url.query_pairs().all(|(key, value)| {
                        key == "l"
                            && !value.is_empty()
                            && value.len() <= 16
                            && value.bytes().all(|c| c.is_ascii_alphabetic() || c == b'-')
                    })
            }
            Some("idmsa.apple.com" | "appleid.apple.com" | "account.apple.com") => {
                url.path().starts_with("/appleauth/") || url.path().starts_with("/auth/")
            }
            _ => false,
        }
    }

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

    // Retain the entire Apple page in its own viewport. Use WebView2 zoom
    // to keep the form usable without changing Apple's content or styling.
    fn login_viewport(width: f32, height: f32) -> (f32, f32, f32) {
        let zoom = (height / 604.).clamp(0.8, 1.);
        (width.min(688. * zoom), height.min(604. * zoom), zoom)
    }
    pub struct SignIn {
        pub direct: bool,
        view: Rc<WebView>,
        _context: WebContext,
        status: Rc<Cell<Status>>,
        result: Rc<RefCell<Option<String>>>,
        visible: Rc<Cell<bool>>,
        bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
        started: Cell<std::time::Instant>,
    }
    impl SignIn {
        // Separate InPrivate WebView. The Apple document gets no native IPC,
        // custom protocol, injected scripts or access to the MusicKit adapter.
        pub fn web_login(window: &Window, root: &Path) -> Option<Self> {
            let folder = root.join("AppleMusicLogin");
            if !folder.is_absolute() || folder.is_symlink() {
                return None;
            }
            std::fs::create_dir_all(&folder).ok()?;
            let mut context = WebContext::new(Some(folder));
            let status = Rc::new(Cell::new(Status::Loading));
            let navigation = status.clone();
            let loaded = status.clone();
            if CREATING.replace(true) {
                return None;
            }
            let view = WebViewBuilder::new_with_web_context(&mut context)
                .with_additional_browser_args("")
                .with_incognito(true)
                .with_visible(false)
                .with_devtools(false)
                .with_autoplay(false)
                .with_browser_accelerator_keys(false)
                .with_browser_extensions_enabled(false)
                .with_navigation_handler(move |address| {
                    let allowed = web_login_allowed(&address);
                    navigation.set(if allowed {
                        Status::Loading
                    } else {
                        Status::Blocked
                    });
                    allowed
                })
                .with_on_page_load_handler(move |event, url| {
                    if matches!(event, wry::PageLoadEvent::Finished)
                        && loaded.get() == Status::Loading
                    {
                        loaded.set(if web_login_allowed(&url) {
                            Status::WebReady
                        } else {
                            Status::Failed
                        });
                    }
                })
                .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
                .with_download_started_handler(|_, _| false)
                .with_url(APPLE_LOGIN)
                .build_as_child(window);
            CREATING.set(false);
            Some(Self {
                direct: true,
                view: Rc::new(view.ok()?),
                _context: context,
                status,
                result: Default::default(),
                visible: Default::default(),
                bounds: Default::default(),
                started: Cell::new(std::time::Instant::now()),
            })
        }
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
                direct: false,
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
            // Same-document routing can bypass NavigationStarting.
            if self.direct
                && self.status.get() == Status::WebReady
                && !self.view.url().is_ok_and(|url| web_login_allowed(&url))
            {
                self.hide();
                self.status.set(Status::Blocked);
            }
            self.status.get()
        }
        pub fn reload(&self) {
            self.started.set(std::time::Instant::now());
            self.status.set(Status::Loading);
            let result = if self.direct {
                self.view.load_url(APPLE_LOGIN)
            } else {
                self.view.reload()
            };
            if result.is_err() {
                self.status.set(Status::Failed);
            }
        }
        pub fn hide(&self) {
            if self.visible.replace(false) {
                let _ = self.view.set_visible(false);
            }
        }
        pub fn surface(&self) -> Div {
            let direct = self.direct;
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
                            let available_width = f32::from(size.width);
                            let available_height = f32::from(size.height);
                            let (width, height) = if direct {
                                let (width, height, zoom) =
                                    login_viewport(available_width, available_height);
                                if view.zoom(f64::from(zoom)).is_err() {
                                    status.set(Status::Failed);
                                    return;
                                }
                                (width, height)
                            } else {
                                (available_width, available_height)
                            };
                            let rect = wry::Rect {
                                position: wry::dpi::LogicalPosition::new(
                                    f32::from(origin.x) + (available_width - width) / 2.,
                                    f32::from(origin.y) + (available_height - height) / 2.,
                                )
                                .into(),
                                size: wry::dpi::LogicalSize::new(width, height).into(),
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
    fn sign_in_fits_available_bounds_and_caps_zoom() {
        for (w, h) in [(1040., 480.), (350., 320.), (1280., 1024.)] {
            let (width, height, zoom) = login_viewport(w, h);
            assert!(width <= w && height <= h && (0.8..=1.).contains(&zoom));
            assert!(width / zoom <= 689.);
        }
    }

    #[test]
    fn direct_sign_in_allows_localized_login_and_blocks_browsing() {
        for url in [
            APPLE_LOGIN,
            "https://music.apple.com/us/login",
            "https://music.apple.com/in/login/",
            "https://music.apple.com/jp/login?l=en-US",
            "https://idmsa.apple.com/appleauth/auth/signin",
        ] {
            assert!(web_login_allowed(url), "{url}");
        }
        for url in [
            SIGN_IN,
            "https://music.apple.com/us/new",
            "https://music.apple.com/us/login?redirect=elsewhere",
            "https://music.apple.com/us/album/title/1",
            "https://music.apple.com/login#home",
            "https://music.apple.com.evil.invalid/login",
            "https://music.apple.com@other.invalid/us/login",
            "https://music.apple.com:444/login",
            "http://music.apple.com/us/login",
            "https://music.apple.com/extra/us/login",
            "https://appleid.apple.com/",
            "file:///tmp/login",
        ] {
            assert!(!web_login_allowed(url), "{url}");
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
    pub struct SignIn {
        pub direct: bool,
    }
    impl SignIn {
        pub fn web_login(_: &Window, _: &Path) -> Option<Self> {
            None
        }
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
