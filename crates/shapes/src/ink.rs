//! Whether words on see-through glass are read better in black or in white, by what lies behind.
use crate::color::{Color, Palette};
use crate::Rect;

/// A small picture of the desktop, to tell how bright it is somewhere.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Shade {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}
impl Shade {
    /// The mean colour of a part of the screen, given in fractions of it.
    pub fn mean(&self, part: Rect) -> Option<Color> {
        let span = |from: f32, len: f32, n: u32| {
            let a = ((from * n as f32).floor().max(0.0) as u32).min(n.saturating_sub(1));
            let b = (((from + len) * n as f32).ceil().max(0.0) as u32).clamp(a + 1, n.max(a + 1));
            a..b
        };
        let (mut sum, mut n) = ([0f32; 3], 0f32);
        for y in span(part.y, part.h, self.h) {
            for x in span(part.x, part.w, self.w) {
                let Some(p) = self.bgra.get(((y * self.w + x) * 4) as usize..).and_then(|p| p.get(..3)) else { continue };
                for (s, v) in sum.iter_mut().zip(p) {
                    *s += *v as f32 / 255.0;
                }
                n += 1.0;
            }
        }
        (n > 0.0).then(|| Color { r: sum[2] / n, g: sum[1] / n, b: sum[0] / n, a: 1.0 })
    }
}

/// Text this strong against the glass stays in the colour of the theme.
const ENOUGH: f32 = 6.0;

/// `Some(dark)`: over `behind` the glass of `pal` takes the text of that theme instead of its own.
pub fn other(pal: &Palette, behind: Color) -> Option<bool> {
    let glass = pal.tint.0;
    let seen = behind.mix(Color { a: 1.0, ..glass }, glass.a);
    let of = |dark| Palette::new(dark, pal.accent, 0.9).text.contrast(seen);
    let own = of(pal.dark);
    (own < ENOUGH && of(!pal.dark) > own).then_some(!pal.dark)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::rgb;
    use crate::rect;

    #[test]
    fn dark_parts_of_the_picture_get_white_words() {
        // The left half is bright, the right half nearly black.
        let px = |c: u8| [c, c, c, 255];
        let bgra = (0..4 * 8).flat_map(|i| px(if i % 8 < 4 { 190 } else { 20 })).collect();
        let s = Shade { w: 8, h: 4, bgra };
        let mut p = Palette::new(false, rgb(0x3060c0), 0.9);
        p.tint.0 = p.tint.0.alpha(0.15);
        assert_eq!(other(&p, s.mean(rect(0.0, 0.0, 0.4, 0.1)).unwrap()), None);
        assert_eq!(other(&p, s.mean(rect(0.6, 0.0, 0.4, 0.1)).unwrap()), Some(true));
        // With body, white glass carries black words over anything.
        p.tint.0 = p.tint.0.alpha(0.8);
        assert_eq!(other(&p, s.mean(rect(0.6, 0.0, 0.4, 0.1)).unwrap()), None);
        // The same the other way round.
        let mut d = Palette::new(true, rgb(0x3060c0), 0.9);
        d.tint.0 = d.tint.0.alpha(0.1);
        assert_eq!(other(&d, rgb(0xe0e0e0)), Some(false));
        assert_eq!(other(&d, rgb(0x202020)), None);
        assert_eq!(Shade::default().mean(rect(0.0, 0.0, 1.0, 1.0)), None);
    }
}
