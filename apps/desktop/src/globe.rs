//! Orthographic globe and flat map. Rasterization and texture sampling run off the UI thread.
use super::*;
use std::{cell::Cell, f32::consts::PI, rc::Rc, sync::OnceLock};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    #[default]
    Flat,
    Mesh,
    Satellite,
}
#[derive(Clone, PartialEq)]
struct View {
    mode: Mode,
    center: [f32; 2],
    light: bool,
    counts: Vec<(u8, usize)>,
    current: u8,
}
struct Frame {
    view: View,
    img: Arc<RenderImage>,
    ids: Vec<u8>,
    width: usize,
}
#[derive(Default)]
pub struct Globe {
    mode: Mode,
    yaw: f32,
    pitch: f32,
    zoom: i8,
    offset: Point<Pixels>,
    start: Option<Point<Pixels>>,
    prev: Point<Pixels>,
    moving: bool,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    frame: Option<Frame>,
    busy: bool,
    presented: Rc<Cell<bool>>,
    diameter: f32,
    hover: Option<[u8; 2]>,
}
struct Mask {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}
impl Mask {
    fn new(svg: &[u8], width: u32, height: u32) -> Self {
        // Blending two neighboring IDs would produce an unrelated country at a border.
        let options = resvg::usvg::Options {
            shape_rendering: resvg::usvg::ShapeRendering::CrispEdges,
            ..Default::default()
        };
        let tree = resvg::usvg::Tree::from_data(svg, &options).expect("geography");
        let mut p = resvg::tiny_skia::Pixmap::new(width, height).unwrap();
        let scale = width as f32 / tree.size().width();
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut p.as_mut(),
        );
        // Each path has a red-channel country index in alphabetical ISO code order.
        let pixels = p
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| if c[3] < 200 { 0 } else { c[0] })
            .collect();
        Self {
            width: width as usize,
            height: height as usize,
            pixels,
        }
    }
    fn sample(&self, u: f32, v: f32) -> (u8, bool) {
        let x = ((self.width as f32 * u) as usize).min(self.width - 1);
        let y = ((self.height as f32 * v) as usize).min(self.height - 1);
        let i = y * self.width + x;
        let id = self.pixels[i];
        (
            id,
            (x > 0 && self.pixels[i - 1] != id) || (y > 0 && self.pixels[i - self.width] != id),
        )
    }
}
fn geometry(flat: bool) -> &'static Mask {
    static FLAT: OnceLock<Mask> = OnceLock::new();
    static EARTH: OnceLock<Mask> = OnceLock::new();
    if flat {
        FLAT.get_or_init(|| Mask::new(include_bytes!("../assets/land.svg"), 2000, 888))
    } else {
        EARTH.get_or_init(|| Mask::new(include_bytes!("../assets/globe.svg"), 2048, 1024))
    }
}
fn texture(light: bool) -> &'static image::RgbImage {
    static DAY: OnceLock<image::RgbImage> = OnceLock::new();
    static NIGHT: OnceLock<image::RgbImage> = OnceLock::new();
    let bytes: &[u8] = if light {
        include_bytes!("../assets/earth.jpg")
    } else {
        include_bytes!("../assets/night.jpg")
    };
    let cache = if light { &DAY } else { &NIGHT };
    cache.get_or_init(|| {
        image::load_from_memory(bytes)
            .expect("bundled NASA map")
            .into_rgb8()
    })
}
fn uv(x: f32, y: f32, z: f32, yaw: f32, tilt: (f32, f32)) -> (f32, f32) {
    let (s, c) = tilt;
    let lng = x.atan2(z * c - y * s) + yaw;
    let lat = (y * c + z * s).clamp(-1., 1.).asin();
    ((0.5 + lng / (2. * PI)).rem_euclid(1.), 0.5 - lat / PI)
}
fn paint(view: View) -> Frame {
    let flat = view.mode == Mode::Flat;
    let mask = geometry(flat);
    let photo = (view.mode == Mode::Satellite).then(|| texture(view.light));
    let (w, h) = if flat { (1500, 666) } else { (544, 544) };
    let mut ids = vec![0u8; w * h];
    let mut colors = [0u8; 256];
    let max = view.counts.iter().map(|p| p.1).max().unwrap_or(1);
    for &(id, count) in &view.counts {
        colors[id as usize] = if id == view.current {
            255
        } else {
            90 + (112 * count / max) as u8
        };
    }
    let [yaw, pitch] = view.center;
    let tilt = pitch.sin_cos();
    let mut data = vec![0u8; 4 * w * h];
    for (i, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let u = (i % w) as f32 / w as f32;
        let v = (i / w) as f32 / h as f32;
        let (x, y) = (2. * u - 1., 1. - 2. * v);
        let z2 = 1. - x * x - y * y;
        if !flat && z2 < 0. {
            continue;
        }
        let z = z2.max(0.).sqrt();
        let (a, b) = if flat { (u, v) } else { uv(x, y, z, yaw, tilt) };
        let (id, edge) = mask.sample(a, b);
        ids[i] = id;
        let strength = colors[id as usize];
        let tone = |v: u8| {
            if view.light {
                240u8.saturating_sub(v)
            } else {
                v
            }
        };
        let mut color = if let Some(tex) = photo {
            let rgb = tex.get_pixel(
                (a * (tex.width() - 1) as f32) as u32,
                (b * (tex.height() - 1) as f32) as u32,
            );
            [rgb[2], rgb[1], rgb[0]]
        } else if flat {
            [tone(if edge {
                21
            } else if id > 0 {
                42
            } else {
                9
            }); 3]
        } else {
            let (a, b) = uv(x, y, -z, yaw, tilt);
            let (_, back) = mask.sample(a, b);
            [tone(if edge {
                130
            } else if back {
                51
            } else {
                22 + (1. - z).mul_add(35., 0.) as u8
            }); 3]
        };
        if strength > 0 {
            let c = if view.light { 255 - strength } else { strength };
            color = [c; 3];
        }
        pixel.copy_from_slice(&[color[0], color[1], color[2], 255]);
    }
    let rgba = image::RgbaImage::from_raw(w as u32, h as u32, data).unwrap();
    Frame {
        view,
        img: Arc::new(RenderImage::new([image::Frame::new(rgba)])),
        ids,
        width: w,
    }
}
impl Globe {
    pub fn ready(&self) -> bool {
        self.presented.get()
            && !self.busy
            && self
                .frame
                .as_ref()
                .is_some_and(|frame| frame.view.mode == self.mode)
    }
    fn change(&mut self, mode: Mode) {
        self.mode = mode;
        self.zoom = 0;
        self.offset = Point::default();
        self.hover = None;
    }
    fn rotate(&mut self, delta: Point<Pixels>) {
        if self.mode == Mode::Flat {
            let size = self.bounds.get().size;
            self.offset.x = (self.offset.x + delta.x).clamp(-size.width * 0.45, size.width * 0.45);
            self.offset.y =
                (self.offset.y + delta.y).clamp(-size.height * 0.45, size.height * 0.45);
        } else {
            self.yaw = (self.yaw - f32::from(delta.x) * 0.008).rem_euclid(2. * PI);
            self.pitch = (self.pitch + f32::from(delta.y) * 0.008).clamp(-1.55, 1.55);
        }
    }
    fn hit(&self, p: Point<Pixels>) -> Option<usize> {
        let f = self.frame.as_ref()?;
        let b = self.bounds.get();
        if !b.contains(&p) || b.size.width <= px(0.) || b.size.height <= px(0.) {
            return None;
        }
        let x = ((p.x - b.left()) / b.size.width * f.width as f32) as usize;
        let y = ((p.y - b.top()) / b.size.height * (f.ids.len() / f.width) as f32) as usize;
        let id = *f.ids.get(y * f.width + x)?;
        id.checked_sub(1).map(usize::from)
    }
}
impl Shell {
    pub fn render_map(&mut self, width: f32, height: f32, cx: &mut Context<Self>) {
        self.globe.diameter = (height - 250.).min(width - 30.).max(140.);
        if self.globe.busy {
            return;
        }
        let current = self.player.current();
        let mut view = View {
            mode: self.globe.mode,
            center: [self.globe.yaw, self.globe.pitch],
            light: self.light,
            current: 0,
            counts: vec![],
        };
        for (i, name) in self.countries.centers.keys().enumerate() {
            let key = <&[u8; 2]>::try_from(name.as_bytes()).unwrap();
            if let Some(tracks) = self.countries.groups.get(key) {
                let id = (i + 1) as u8;
                view.counts.push((id, tracks.len()));
                if current.is_some_and(|j| tracks.contains(&j)) {
                    view.current = id;
                }
            }
        }
        if self.globe.frame.as_ref().is_some_and(|f| f.view == view) {
            return;
        }
        self.globe.busy = true;
        cx.spawn(async move |this, cx| {
            let frame = cx
                .background_executor()
                .spawn(async move { paint(view) })
                .await;
            apple_web::wait_for_window(cx).await;
            let _ = this.update(cx, |s, cx| {
                s.globe.presented = Default::default();
                if let Some(prev) = s.globe.frame.replace(frame) {
                    cx.drop_image(prev.img, None);
                }
                s.globe.busy = false;
                cx.notify();
            });
        })
        .detach();
    }
    fn region(&self, p: Point<Pixels>) -> Option<[u8; 2]> {
        let n = self.globe.hit(p)?;
        let key = self
            .countries
            .centers
            .keys()
            .nth(n)?
            .as_bytes()
            .try_into()
            .ok()?;
        self.countries.groups.contains_key(&key).then_some(key)
    }
    pub fn world_view(&self, side: f32, cx: &mut Context<Self>) -> Div {
        let g = &self.globe;
        let d = g.diameter * (1. + g.zoom as f32 * 0.25);
        let (width, height) = if g.mode == Mode::Flat {
            (side, side * 0.444)
        } else {
            (d, d)
        };
        let bounds = g.bounds.clone();
        let presented = g.presented.clone();
        let world = div()
            .relative()
            .left(g.offset.x)
            .top(g.offset.y)
            .w(px(width))
            .h(px(height))
            .flex_none()
            .when_some(g.frame.as_ref(), |d, f| {
                d.child(img(f.img.clone()).size_full())
            })
            .child(
                canvas(
                    move |b, _, _| bounds.set(b),
                    move |_, _, _, _| presented.set(true),
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                    s.globe.start = Some(e.position);
                    s.globe.prev = e.position;
                    s.globe.moving = false;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if let Some(start) = s.globe.start
                    && e.pressed_button == Some(MouseButton::Left)
                {
                    if (start.x - e.position.x).abs() + (start.y - e.position.y).abs() > px(4.) {
                        s.globe.moving = true;
                    }
                    if s.globe.moving {
                        s.globe.rotate(e.position - s.globe.prev);
                        s.globe.prev = e.position;
                        s.globe.hover = None;
                        cx.notify();
                    }
                } else {
                    let code = s.region(e.position);
                    if code != s.globe.hover {
                        s.globe.hover = code;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, e: &MouseUpEvent, w, cx| {
                    if s.globe.start.take().is_some()
                        && !s.globe.moving
                        && let Some(code) = s.region(e.position)
                    {
                        s.act(Intent::Go(Page::Country(code)), w);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.globe.start = None),
            );
        col()
            .relative()
            .size_full()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(world)
            .when_some(g.hover, |d, code| {
                let n = self.countries.groups.get(&code).map_or(0, Vec::len);
                d.child(
                    div()
                        .absolute()
                        .top_3()
                        .left_3()
                        .bg(self.color(2))
                        .rounded_lg()
                        .p_2()
                        .child(format!(
                            "{} · {}",
                            String::from_utf8_lossy(&code),
                            self.count_label(n)
                        )),
                )
            })
    }
    pub fn map_view(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let mode = self.globe.mode;
        let mut controls = row().absolute().bottom_4().left_4().gap_1();
        for (id, label, target) in [
            ("flat", "2D", Mode::Flat),
            (
                "globe",
                "3D",
                if mode == Mode::Satellite {
                    mode
                } else {
                    Mode::Mesh
                },
            ),
            ("mesh", self.tr("Mesh", "メッシュ"), Mode::Mesh),
            ("satellite", self.tr("Satellite", "衛星"), Mode::Satellite),
        ] {
            if mode == Mode::Flat && matches!(id, "satellite" | "mesh") {
                continue;
            }
            let selected = mode == target;
            controls = controls.child(
                row()
                    .id(id)
                    .rounded_full()
                    .cursor_pointer()
                    .h(px(34.))
                    .px_3()
                    .bg(self.color(if selected { 4 } else { 2 }))
                    .text_color(self.color(if selected { 0 } else { 4 }))
                    .child(label)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.globe.change(target);
                        cx.notify();
                    })),
            );
        }
        for (id, label, by) in [("zoom-in", "+", 1), ("zoom-out", "−", -1)] {
            controls = controls.child(
                row()
                    .id(id)
                    .cursor_pointer()
                    .justify_center()
                    .rounded_full()
                    .bg(self.color(2))
                    .size(px(34.))
                    .child(label)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.globe.zoom = (s.globe.zoom + by).clamp(0, 6);
                        cx.notify();
                    })),
            );
        }
        let max = self.countries.groups.values().map(Vec::len).max();
        self.country_map(width * (1. + self.globe.zoom as f32 * 0.25), cx)
            .child(controls)
            .when_some(max, |d, n| {
                d.child(
                    self.note(self.count_label(n))
                        .absolute()
                        .bottom_6()
                        .right_4(),
                )
            })
    }
}

pub fn verify(stage: u8, frame: u32, window: &mut Window, cx: &mut Context<Shell>) {
    cx.on_next_frame(window, move |s, w, cx| {
        assert!(frame < 600, "globe stage {stage}");
        if frame < 4 || !s.globe.ready() {
            cx.notify();
            verify(stage, frame + 1, w, cx);
            return;
        }
        match stage {
            0 => {
                let b = s.globe.bounds.get();
                let [x, y, _, _] = s.countries.centers["IN"];
                let p = point(
                    b.left() + b.size.width * (x / 1000.),
                    b.top() + b.size.height * (y / 444.),
                );
                assert_eq!(s.region(p), Some(*b"IN"));
                capture(w, "flat");
                s.globe.change(Mode::Mesh);
                s.globe.yaw = 79.5_f32.to_radians();
                s.globe.pitch = 22.8_f32.to_radians();
            }
            1 => {
                capture(w, "mesh");
                assert_eq!(s.region(s.globe.bounds.get().center()), Some(*b"IN"));
                s.globe.change(Mode::Satellite);
                s.light = true;
            }
            2 => {
                capture(w, "satellite");
                s.globe.rotate(point(px(110.), px(12.)));
                s.light = false;
            }
            3 => {
                capture(w, "night");
                println!(
                    "PASS 2D and globe country picking, mesh, satellite day/night and rotation"
                );
                w.remove_window();
                return;
            }
            _ => unreachable!(),
        }
        cx.notify();
        verify(stage + 1, 0, w, cx);
    });
}
#[cfg(test)]
mod tests {
    use super::uv;
    #[test]
    fn projected_center_matches_orientation() {
        let (u, v) = uv(
            0.,
            0.,
            1.,
            90_f32.to_radians(),
            30_f32.to_radians().sin_cos(),
        );
        assert!((u - 0.75).abs() < 0.0001 && (v - 1. / 3.).abs() < 0.0001);
    }
}
