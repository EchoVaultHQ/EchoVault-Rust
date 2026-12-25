use super::Shell;
use gpui::{Context, RenderImage, Window, px, size};
use std::sync::{Arc, Weak};

pub fn start(window: &mut Window, cx: &mut Context<Shell>) {
    advance(0, Vec::new(), window, cx);
}

// Leave multiple painted frames between changes so GPUI can retire old frame data.
fn advance(
    frame: u8,
    mut prior: Vec<Weak<RenderImage>>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    cx.on_next_frame(window, move |shell, window, cx| {
        let width = f32::from(window.viewport_size().width);
        let live = shell.covers.entries().count();
        match frame {
            1 | 8 | 32 => {
                shell.simulation.play(if frame == 8 { 1 } else { 0 });
            }
            3 | 10 | 34 => {
                let source = if frame == 10 { "Apple Music" } else { "Local" };
                assert!(shell.simulation.status().contains(source));
                shell.simulation.toggle();
                assert!(shell.simulation.status().ends_with("Paused"));
            }
            4 | 11 | 35 => {
                shell.simulation.toggle();
                let status = shell.simulation.status();
                assert!(status.ends_with("Playing"));
                println!("{status}");
            }
            5 => {
                assert!((1..100).contains(&live));
                println!(
                    "initial width={width} scale={} covers={live} columns={}",
                    window.scale_factor(),
                    shell.columns
                );
                shell.library.select(9999);
                shell.reveal(window);
            }
            12 => {
                assert!(shell.covers.entries().any(|(id, _)| id == 9999));
                assert!(shell.covers.released > 0);
                println!("end covers={live} drops={}", shell.covers.released);
                window.resize(size(px(580.), px(480.)));
            }
            24 => {
                assert!(
                    width < 640. && shell.columns == 3,
                    "narrow width {width}, columns {}",
                    shell.columns
                );
                assert_eq!(shell.library.selected(), Some(9999));
                println!(
                    "narrow width={width} covers={live} columns={}",
                    shell.columns
                );
                window.resize(size(px(1040.), px(680.)));
            }
            36 => {
                assert!(width > 980. && shell.columns >= 4);
                assert!(shell.covers.entries().any(|(id, _)| id == 9999));
                println!("wide width={width} covers={live} columns={}", shell.columns);
                prior.extend(
                    shell
                        .covers
                        .entries()
                        .map(|(_, image)| Arc::downgrade(image)),
                );
                shell.library.search("no such fixture".into());
            }
            44 => {
                assert_eq!(live, 0);
                assert!(!prior.is_empty() && prior.iter().all(|image| image.upgrade().is_none()));
                println!(
                    "released {} decoded images, {} total GPUI drops",
                    prior.len(),
                    shell.covers.released
                );
                shell.library.search(String::new());
                shell.reveal(window);
            }
            51 => {
                assert!(shell.covers.entries().any(|(id, _)| id == 0));
                println!("PASS restored first album, covers={live}");
                window.remove_window();
                return;
            }
            _ => {}
        }
        cx.notify();
        advance(frame + 1, prior, window, cx);
    });
}
