//! Letters for the text tool, taken from a font that comes with the system.

use std::collections::HashMap;

use ab_glyph::{Font as _, FontVec, PxScale, ScaleFont};

use crate::log;

/// Width and height of the texture that all letters share.
pub const ATLAS: u32 = 2048;

#[cfg(windows)]
const FILES: &[&str] =
    &["C:/Windows/Fonts/seguisb.ttf", "C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/arial.ttf"];
#[cfg(not(windows))]
const FILES: &[&str] = &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc"];

#[derive(Clone, Copy, Debug, Default)]
pub struct Glyph {
    /// From the pen position on the baseline to the top left corner.
    pub offset: [f32; 2],
    /// Corner and size in the texture. No size means nothing to draw, like a space.
    pub place: [f32; 4],
    pub advance: f32,
}

/// A letter that the GPU does not have yet.
pub struct Upload {
    pub at: [u32; 2],
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}

/// Reads the font only when the first letter is needed.
#[derive(Default)]
pub struct Font {
    face: Option<FontVec>,
    missing: bool,
    glyphs: HashMap<(char, u32), Glyph>,
    /// Letters are put in rows; this is where the next one goes, and the height of the row.
    next: [u32; 2],
    row: u32,
    pub uploads: Vec<Upload>,
}

impl Font {
    fn face(&mut self) -> Option<&FontVec> {
        if self.face.is_none() && !self.missing {
            self.face = FILES
                .iter()
                .find_map(|file| FontVec::try_from_vec_and_index(std::fs::read(file).ok()?, 0).ok());
            self.missing = self.face.is_none();
            if self.missing {
                log::write("the text tool does not work: no usable font found");
            }
        }
        self.face.as_ref()
    }

    /// Distances from the top of a line to its baseline and to the next line.
    pub fn line(&mut self, size: u32) -> [f32; 2] {
        self.face().map_or([size as f32 * 0.8, size as f32], |face| {
            let face = face.as_scaled(size as f32);
            [face.ascent(), face.height() + face.line_gap()]
        })
    }

    pub fn glyph(&mut self, letter: char, size: u32) -> Glyph {
        if let Some(glyph) = self.glyphs.get(&(letter, size)) {
            return *glyph;
        }
        let Some(face) = self.face() else { return Glyph::default() };
        let id = face.glyph_id(letter);
        let advance = face.as_scaled(size as f32).h_advance(id);
        let outline = face.outline_glyph(id.with_scale(PxScale::from(size as f32)));
        let mut glyph = Glyph { advance, ..Default::default() };
        if let Some(outline) = outline {
            let bounds = outline.px_bounds();
            let (w, h) = (bounds.width() as u32 + 2, bounds.height() as u32 + 2); // an empty edge
            if self.next[0] + w > ATLAS {
                self.next = [0, self.next[1] + self.row];
                self.row = 0;
            }
            if self.next[1] + h <= ATLAS && w <= ATLAS {
                let mut pixels = vec![0; (w * h) as usize];
                outline.draw(|x, y, cover| {
                    pixels[((y + 1) * w + x + 1) as usize] = (cover * 255.0).round() as u8;
                });
                glyph.offset = [bounds.min.x - 1.0, bounds.min.y - 1.0];
                glyph.place = [self.next[0], self.next[1], w, h].map(|v| v as f32);
                self.uploads.push(Upload { at: self.next, size: [w, h], pixels });
                self.next[0] += w;
                self.row = self.row.max(h);
            } // else the texture is full, after many hundreds of large letters: leave a gap
        }
        self.glyphs.insert((letter, size), glyph);
        glyph
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_get_their_own_place_and_are_made_once() {
        let mut font = Font::default();
        let letters: Vec<Glyph> = "Aag!Wé".chars().map(|c| font.glyph(c, 40)).collect();
        assert_eq!(font.uploads.len(), letters.len());
        for (i, a) in letters.iter().enumerate() {
            assert!(a.advance > 5.0 && a.place[2] > 2.0);
            for b in &letters[..i] {
                let apart = (0..2).any(|k| {
                    a.place[k] >= b.place[k] + b.place[k + 2] || b.place[k] >= a.place[k] + a.place[k + 2]
                });
                assert!(apart);
            }
        }
        font.glyph('A', 40);
        assert_eq!(font.uploads.len(), letters.len());
        assert_eq!(font.glyph(' ', 40).place[2], 0.0);
        let [baseline, next] = font.line(40);
        assert!(baseline > 20.0 && next > baseline);
    }

    #[test]
    fn a_full_texture_leaves_gaps_instead_of_failing() {
        let mut font = Font::default();
        for size in 300..340 {
            for c in 'A'..='H' {
                let place = font.glyph(c, size).place;
                assert!(place[0] + place[2] <= ATLAS as f32 && place[1] + place[3] <= ATLAS as f32);
            }
        }
    }
}
