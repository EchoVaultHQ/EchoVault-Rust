//! Official IFrame API bindings. This document has no Apple grant or account access.
use super::*;
use std::{cell::Cell, rc::Rc};

fn set(o: &Object, k: &str, v: &JsValue) -> Result<(), JsValue> {
    Reflect::set(o, &k.into(), v).map(|_| ())
}
fn call(player: &JsValue, name: &str) -> Result<JsValue, JsValue> {
    method(player, name)?.call0(player)
}
fn number(player: &JsValue, name: &str) -> f64 {
    call(player, name)
        .ok()
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite())
        .unwrap_or(0.)
}
fn controls(player: JsValue, level: f64) -> Result<(), JsValue> {
    let serial = Rc::new(Cell::new(0_u32));
    let generation = serial.clone();
    let target = player.clone();
    let action = Closure::<dyn FnMut(u32, u32, f64)>::new(move |seq: u32, op: u32, value: f64| {
        let result = match op {
            1 => call(&target, "pauseVideo"),
            2 => call(&target, "playVideo"),
            3 => method(&target, "seekTo")
                .and_then(|f| f.call2(&target, &value.into(), &JsValue::TRUE)),
            4 => method(&target, "setVolume").and_then(|f| f.call1(&target, &value.into())),
            _ => return,
        };
        if result.is_err() {
            let _ = notify("error");
            return;
        }
        generation.set(seq);
    });
    Reflect::set(&js_sys::global(), &"echoControl".into(), action.as_ref())?;
    action.forget();
    method(&player, "setVolume")?.call1(&player, &level.into())?;
    let tick = Closure::<dyn FnMut()>::new(move || {
        let state = number(&player, "getPlayerState") as i32;
        let at = (number(&player, "getCurrentTime") * 1000.) as u64;
        let duration = (number(&player, "getDuration") * 1000.) as u64;
        let _ = notify(&format!("{}:{state}:{at}:{duration}", serial.get()));
    });
    web_sys::window()
        .ok_or(JsValue::NULL)?
        .set_interval_with_callback_and_timeout_and_arguments_0(
            tick.as_ref().unchecked_ref(),
            250,
        )?;
    tick.forget();
    notify("ready")
}
fn create(root: Element) -> Result<(), JsValue> {
    let yt = property(&js_sys::global(), "YT")?;
    let ctor = method(&yt, "Player")?;
    let level = root
        .get_attribute("data-level")
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(50.);
    let opts = Object::new();
    set(&opts, "width", &"100%".into())?;
    set(&opts, "height", &"100%".into())?;
    if let Some(video) = root.get_attribute("data-video") {
        set(&opts, "videoId", &video.into())?;
    }
    let vars = Object::new();
    set(&vars, "origin", &"https://evyoutube.localhost".into())?;
    set(&vars, "playsinline", &1.into())?;
    set(
        &vars,
        "start",
        &root
            .get_attribute("data-start")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0)
            .into(),
    )?;
    set(&opts, "playerVars", &vars)?;
    let events = Object::new();
    let ready = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
        if property(&event, "target")
            .and_then(|p| controls(p, level))
            .is_err()
        {
            let _ = notify("error");
        }
    });
    set(&events, "onReady", ready.as_ref())?;
    ready.forget();
    for (name, message) in [("onError", "error"), ("onAutoplayBlocked", "blocked")] {
        let handler = Closure::<dyn FnMut()>::new(move || {
            let _ = notify(message);
        });
        set(&events, name, handler.as_ref())?;
        handler.forget();
    }
    set(&opts, "events", &events)?;
    let args = js_sys::Array::new();
    args.push(&"yt-host".into());
    args.push(&opts);
    Reflect::construct(&ctor, &args)?;
    Ok(())
}
pub fn mount(doc: web_sys::Document, root: Element) -> Result<(), JsValue> {
    let on_load = Closure::<dyn FnMut()>::new(move || {
        if create(root.clone()).is_err() {
            let _ = notify("error");
        }
    });
    Reflect::set(
        &js_sys::global(),
        &"onYouTubeIframeAPIReady".into(),
        on_load.as_ref(),
    )?;
    on_load.forget();
    let script = doc.create_element("script")?;
    script.set_attribute("src", "https://www.youtube.com/iframe_api")?;
    doc.body().ok_or(JsValue::NULL)?.append_child(&script)?;
    Ok(())
}
