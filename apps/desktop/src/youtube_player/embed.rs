use super::*;
use std::{borrow::Cow, path::Path};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};
const PAGE: &str = "https://evyoutube.localhost/index.html";
pub struct View {
    web: WebView,
    _context: WebContext,
    inbox: Receiver<String>,
    bounds: Cell<Option<Bounds<Pixels>>>,
}
impl View {
    pub fn message(&self) -> Option<String> {
        self.inbox.try_recv().ok()
    }
    pub fn place(&self, area: Bounds<Pixels>) -> bool {
        if self.bounds.get() == Some(area) {
            return true;
        }
        let width = f32::from(area.size.width);
        if width < 200. || f32::from(area.size.height) < 200. {
            return false;
        }
        let rect = wry::Rect {
            position: wry::dpi::LogicalPosition::new(
                f32::from(area.origin.x),
                f32::from(area.origin.y),
            )
            .into(),
            size: wry::dpi::LogicalSize::new(width, f32::from(area.size.height)).into(),
        };
        if self.web.set_bounds(rect).is_err() || self.web.set_visible(true).is_err() {
            return false;
        }
        self.bounds.set(Some(area));
        true
    }
    pub fn control(&self, seq: u32, code: u8, value: f64) -> bool {
        // Only finite numeric arguments cross the generated Rust binding.
        value.is_finite()
            && self
                .web
                .evaluate_script(&format!("globalThis.echoControl({seq},{code},{value})"))
                .is_ok()
    }
}
pub fn open(window: &Window, path: &Path, start: Option<&Start>, volume: u16) -> Option<View> {
    let folder = path.parent()?.join("YouTubePlayer");
    if !folder.is_absolute() || folder.is_symlink() {
        return None;
    }
    std::fs::create_dir_all(&folder).ok()?;
    let mut context = WebContext::new(Some(folder));
    let data = if let Some(req) = start {
        req.source.check_scope(&Default::default()).ok()?;
        let SourceId::YouTube { video } = &req.source else {
            return None;
        };
        format!(
            r#"data-video="{video}" data-start="{}" data-level="{}""#,
            req.offset.as_secs(),
            volume / 100
        )
    } else {
        String::new()
    };
    let html = format!(
        r#"<!doctype html><meta charset="utf-8"><style>html,body,#yt-host{{margin:0;width:100%;height:100%;border:0;background:black;overflow:hidden}}</style><body><div id="yt-host" {data}></div><script type="module" src="/echovault_apple_login.js"></script></body>"#
    );
    let (send, inbox) = mpsc::sync_channel(32);
    if apple_web::CREATING.replace(true) {
        return None;
    }
    let view=WebViewBuilder::new_with_web_context(&mut context)
        .with_additional_browser_args("").with_incognito(true).with_visible(false)
        .with_devtools(false).with_autoplay(true).with_browser_extensions_enabled(false)
        .with_https_scheme(true)
        .with_custom_protocol("evyoutube".into(),move |_,request|{
            let mut response=wry::http::Response::builder()
                .header("Cache-Control","no-store")
                .header("Referrer-Policy","strict-origin-when-cross-origin")
                .header("Content-Security-Policy","default-src 'none'; script-src 'self' 'wasm-unsafe-eval' https://www.youtube.com https://s.ytimg.com; style-src 'unsafe-inline'; connect-src 'self' https://www.youtube.com; frame-src https://www.youtube.com; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
            let (mime,body):(&str,Cow<'static,[u8]>)=match request.uri().path(){
                "/index.html"=>("text/html; charset=utf-8",Cow::Owned(html.clone().into_bytes())),
                "/echovault_apple_login.js"=>("text/javascript",Cow::Borrowed(include_bytes!(concat!(env!("OUT_DIR"),"/echovault_apple_login.js")))),
                "/echovault_apple_login_bg.wasm"=>("application/wasm",Cow::Borrowed(include_bytes!(concat!(env!("OUT_DIR"),"/echovault_apple_login_bg.wasm")))),
                _=>{response=response.status(404);("text/plain",Cow::Borrowed(&[]))},
            };
            response.header("Content-Type",mime).body(body).expect("static headers")
        })
        .with_navigation_handler(|address|address==PAGE)
        .with_new_window_req_handler(|_,_|NewWindowResponse::Deny)
        .with_download_started_handler(|_,_|false)
        .with_ipc_handler(move |msg|{
            if msg.uri()==PAGE && msg.body().len()<=96{let _=send.try_send(msg.into_body());}
        })
        .with_url(PAGE).build_as_child(window);
    apple_web::CREATING.set(false);
    Some(View {
        web: view.ok()?,
        _context: context,
        inbox,
        bounds: Default::default(),
    })
}
