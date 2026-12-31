//! Rust entry point for Apple's MusicKit JS SDK. Runs only in the private authorization view.
use js_sys::{Function, Object, Promise, Reflect};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::Element;
mod youtube;

fn property(owner: &JsValue, key: &str) -> Result<JsValue, JsValue> {
    Reflect::get(owner, &key.into())
}

fn method(owner: &JsValue, key: &str) -> Result<Function, JsValue> {
    property(owner, key)?.dyn_into()
}

fn notify(message: &str) -> Result<(), JsValue> {
    let ipc = property(&js_sys::global(), "ipc")?;
    method(&ipc, "postMessage")?.call1(&ipc, &message.into())?;
    Ok(())
}

async fn connect(button: Element, music: JsValue) {
    let _ = button.set_attribute("disabled", "");
    let pending = method(&music, "authorize").and_then(|f| f.call0(&music));
    if let Ok(pending) = pending
        && let Ok(result) = JsFuture::from(Promise::resolve(&pending)).await
        && let Some(grant) = result
            .as_string()
            .or_else(|| property(&music, "musicUserToken").ok()?.as_string())
        && !grant.is_empty()
        && notify(&format!("grant:{grant}")).is_ok()
    {
        return;
    }
    button.set_text_content(Some("Try Apple Music sign-in again"));
    let _ = button.remove_attribute("disabled");
    let _ = notify("denied");
}

async fn prepare(document: web_sys::Document, button: Element) -> Result<(), JsValue> {
    let root = document.document_element().ok_or(JsValue::NULL)?;
    let token = root.get_attribute("data-config").ok_or(JsValue::NULL)?;
    root.remove_attribute("data-config")?;
    let kit = property(&js_sys::global(), "MusicKit")?;
    if token.is_empty() {
        method(&kit, "configure")?;
        method(&kit, "getInstance")?;
        return notify("sdk-tested");
    }
    let options = Object::new();
    let app = Object::new();
    Reflect::set(&app, &"name".into(), &"EchoVault".into())?;
    Reflect::set(&app, &"build".into(), &"3".into())?;
    Reflect::set(&options, &"app".into(), &app)?;
    Reflect::set(&options, &"developerToken".into(), &token.into())?;
    let configured = method(&kit, "configure")?.call1(&kit, &options)?;
    JsFuture::from(Promise::resolve(&configured)).await?;
    let music = method(&kit, "getInstance")?.call0(&kit)?;
    let control = button.clone();
    let handler = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if event.is_trusted() {
            spawn_local(connect(control.clone(), music.clone()));
        }
    });
    button.add_event_listener_with_callback("click", handler.as_ref().unchecked_ref())?;
    handler.forget();
    button.remove_attribute("disabled")?;
    notify("ready")
}

#[wasm_bindgen(start)]
pub fn start() {
    if let Some(doc) = web_sys::window().and_then(|w| w.document())
        && let Some(root) = doc.get_element_by_id("yt-host")
    {
        if youtube::mount(doc, root).is_err() {
            let _ = notify("error");
        }
        return;
    }
    spawn_local(async {
        if let Some(doc) = web_sys::window().and_then(|w| w.document())
            && let Some(button) = doc.get_element_by_id("authorize")
            && prepare(doc, button).await.is_err()
        {
            let _ = notify("configuration-failed");
        }
    });
}
