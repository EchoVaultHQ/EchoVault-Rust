use gpui::{RenderImage, Window};
use image::{Frame, Rgba, RgbaImage};
use std::{collections::HashMap, sync::Arc};

pub fn pixel_size(scale: f32) -> u32 {
    (100. * scale).round().clamp(1., 400.) as u32
}

/// Album IDs are immutable and unique across both synthetic providers.
#[derive(Default)]
pub struct Covers {
    images: HashMap<(usize, u32), Arc<RenderImage>>,
    pub released: usize,
}

impl Covers {
    pub fn get(&mut self, id: usize, side: u32) -> Arc<RenderImage> {
        self.images
            .entry((id, side))
            .or_insert_with(|| {
                let seed = id as u32;
                let pixels = RgbaImage::from_fn(side, side, |x, y| {
                    let u = x * 255 / side;
                    let v = y * 255 / side;
                    let band = ((u + v + seed * 23) / 35) % 2;
                    // GPUI accepts BGRA pixels. No files or network sources are involved.
                    Rgba([
                        (80 + seed * 17 + u / 2) as u8,
                        (45 + v / 3 + band * 50) as u8,
                        (seed * 31 + 55 + u / 3) as u8,
                        255,
                    ])
                });
                Arc::new(RenderImage::new([Frame::new(pixels)]))
            })
            .clone()
    }

    pub fn retain(&mut self, keep: impl Fn(usize, u32) -> bool, window: &mut Window) {
        self.images.retain(|&(id, side), image| {
            if keep(id, side) {
                return true;
            }
            window
                .drop_image(image.clone())
                .expect("release fixture atlas entry");
            self.released += 1;
            false
        });
    }

    pub fn entries(&self) -> impl Iterator<Item = (usize, &Arc<RenderImage>)> {
        self.images.iter().map(|(&(id, _), image)| (id, image))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_scale_does_not_change_logical_layout() {
        let library = echovault_desktop::fixture::Library::default();
        for (scale, width, side) in [
            (1., 1080, 100),
            (1.25, 1350, 125),
            (1.5, 1620, 150),
            (2., 2160, 200),
        ] {
            assert_eq!(pixel_size(scale), side);
            assert_eq!(library.layout((width as f32 / scale) as usize).columns, 4);
        }
    }

    #[test]
    fn cover_identity_includes_album_and_pixel_size() {
        let mut covers = Covers::default();
        let original = covers.get(12, 100);
        assert!(Arc::ptr_eq(&original, &covers.get(12, 100)));
        assert!(!Arc::ptr_eq(&original, &covers.get(13, 100)));
        for side in [125, 150, 200] {
            let resized = covers.get(12, side);
            assert!(!Arc::ptr_eq(&original, &resized));
            assert_eq!(
                resized.as_bytes(0).unwrap().len(),
                (side * side * 4) as usize
            );
        }
    }
}
