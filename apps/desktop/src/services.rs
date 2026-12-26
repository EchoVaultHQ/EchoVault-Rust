use echovault_domain::SourceId;
use image::{ImageReader, RgbaImage};
use std::collections::VecDeque;
#[derive(Clone, PartialEq, Eq)]
pub struct Key(pub SourceId, pub u64, pub u32);
pub struct Art {
    pub pixels: RgbaImage,
    pub palette: [u8; 3],
}
pub struct Cache {
    images: VecDeque<(Key, Art)>,
    limit: usize,
    used: usize,
    generation: u64,
}
impl Cache {
    pub fn new(bytes: usize) -> Self {
        Self {
            images: VecDeque::new(),
            limit: bytes,
            used: 0,
            generation: 0,
        }
    }
    pub fn cancel(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }
    pub fn load(&mut self, key: Key, data: &[u8], generation: u64) -> Option<&Art> {
        if generation != self.generation
            || !(1..=1024).contains(&key.2)
            || data.len() > 8 * 1024 * 1024
        {
            return None;
        }
        if let Some(i) = self.images.iter().position(|(k, _)| k == &key) {
            let hit = self.images.remove(i)?;
            self.images.push_front(hit);
            return Some(&self.images[0].1);
        }
        let mut reader = ImageReader::new(std::io::Cursor::new(data))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let pixels = reader.decode().ok()?.thumbnail(key.2, key.2).into_rgba8();
        let weight = pixels.len();
        if weight > self.limit || weight == 0 {
            return None;
        }
        let mut sums = [0u64; 3];
        let mut alpha = 0;
        for p in pixels.pixels() {
            for i in 0..3 {
                sums[i] += p[i] as u64 * p[3] as u64;
            }
            alpha += p[3] as u64;
        }
        if alpha == 0 {
            return None;
        }
        let palette = sums.map(|s| (s / alpha) as u8);
        self.images.retain(|(k, a)| {
            if k.0 == key.0 && k.1 != key.1 {
                self.used -= a.pixels.len();
                false
            } else {
                true
            }
        });
        while self.used + weight > self.limit {
            self.used -= self.images.pop_back()?.1.pixels.len();
        }
        self.used += weight;
        self.images.push_front((key, Art { pixels, palette }));
        Some(&self.images[0].1)
    }
}

pub fn lyrics(input: &str) -> Vec<(u64, String)> {
    let mut lines = vec![];
    for mut line in input.trim_start_matches('\u{feff}').split(['\r', '\n']) {
        let mut starts = vec![];
        while let Some((tag, text)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
            let Some((min, rest)) = tag.split_once(':') else {
                break;
            };
            let Some((sec, frac)) = rest.split_once('.') else {
                break;
            };
            if min.len() != 2
                || sec.len() != 2
                || !(2..=3).contains(&frac.len())
                || ![min, sec, frac]
                    .iter()
                    .all(|s| s.bytes().all(|b| b.is_ascii_digit()))
            {
                break;
            }
            let parse = |s: &str| s.parse::<u64>().unwrap();
            starts.push(
                parse(min) * 60000
                    + parse(sec) * 1000
                    + parse(frac) * if frac.len() == 2 { 10 } else { 1 },
            );
            line = text;
        }
        lines.extend(starts.into_iter().map(|t| (t, line.trim().to_owned())));
    }
    lines.sort_by_key(|l| l.0);
    lines
}

#[test]
fn repeated_browsing() {
    let mut buf = std::io::Cursor::new(vec![]);
    RgbaImage::from_pixel(40, 40, image::Rgba([12, 34, 56, 255]))
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    let mut cache = Cache::new(2048);
    let key = |i| Key(SourceId::Local { content: i % 4 }, i, 16);
    for i in 0..100 {
        assert_eq!(
            cache.load(key(i), buf.get_ref(), 0).unwrap().palette,
            [12, 34, 56]
        );
        assert!(cache.used <= 2048);
    }
    let next = cache.cancel();
    assert!(cache.load(key(99), buf.get_ref(), 0).is_none());
    assert!(cache.load(key(100), &[], next).is_none());
    assert!(
        cache
            .load(
                Key(SourceId::Local { content: 1 }, 1, 9999),
                buf.get_ref(),
                next
            )
            .is_none()
    );
}
#[test]
fn lrc_tags() {
    let lines = lyrics("\u{feff}[00:02.12][00:00.123] 空\r\n[bad]\n[00:01.99]雨");
    assert_eq!(
        lines,
        [(123, "空".into()), (1990, "雨".into()), (2120, "空".into())]
    );
}
