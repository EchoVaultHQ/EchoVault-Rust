//! Manual, signed-out capability check. Never load a track or an EchoVault profile.
#![forbid(unsafe_code)]
#[cfg(not(windows))]
fn main() {
    eprintln!("This probe requires Windows WebView2.");
}

#[cfg(windows)]
fn main() {
    use gpui::{prelude::*, *};
    use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};
    const TEST: &str = "https://shaka-project.github.io/shaka-player-release/support.html";
    struct Probe {
        _view: WebView,
        _context: WebContext,
        _dir: tempfile::TempDir,
    }
    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(780.), px(590.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |w, cx| {
                let regular = std::env::args().any(|a| a == "--regular");
                w.set_window_title(if regular {
                    "EchoVault WebView2 probe regular"
                } else {
                    "EchoVault WebView2 probe private"
                });
                let dir = tempfile::tempdir().unwrap();
                let mut context = WebContext::new(Some(dir.path().to_owned()));
                let view = WebViewBuilder::new_with_web_context(&mut context)
                    .with_additional_browser_args("")
                    .with_incognito(!regular)
                    .with_autoplay(false)
                    .with_devtools(false)
                    .with_browser_extensions_enabled(false)
                    .with_navigation_handler(|s| s == TEST)
                    .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
                    .with_download_started_handler(|_, _| false)
                    .with_bounds(wry::Rect {
                        position: wry::dpi::LogicalPosition::new(0, 30).into(),
                        size: wry::dpi::LogicalSize::new(760, 520).into(),
                    })
                    .with_url(TEST)
                    .build_as_child(w)
                    .expect("WebView2 child");
                cx.new(|_| Probe {
                    _view: view,
                    _context: context,
                    _dir: dir,
                })
            },
        )
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(90))
                .await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
