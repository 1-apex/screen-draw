//! The one thing the GPU draws. Built on the CPU in physical pixels.

use bytemuck::{Pod, Zeroable};

pub type Vec2 = [f32; 2];
pub type Color = [f32; 4];

// Must match shader.wgsl.
const LINE: f32 = 0.0;
const RECT: f32 = 1.0;
const ARC: f32 = 2.0;
const IMAGE: f32 = 3.0;
const GLYPH: f32 = 4.0;
/// The blend mode times this is added to `kind`.
const MODES: f32 = 10.0;

/// What happens where a shape covers something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    Over,
    /// The stronger one wins instead of both adding up. See-through strokes need it: they are made
    /// of many overlapping pieces that must look like one.
    Merged,
    /// Removes what is below.
    Erase,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Shape {
    pub geo: [f32; 4],
    pub radius: f32,
    pub outline: f32,
    pub softness: f32,
    kind: f32,
    pub from: Color,
    pub to: Color,
    /// Arc: middle angle and half the opening. Image: layer. Glyph: its place in the glyph texture.
    extra: [f32; 4],
}

/// A rectangle with round corners, turned by an angle.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct RoundBox {
    pub center: Vec2,
    pub half: Vec2,
    pub radius: f32,
    pub angle: f32,
}

impl Shape {
    /// A line with round ends.
    pub fn line(a: Vec2, b: Vec2, width: f32, color: Color) -> Self {
        Self {
            geo: [a[0], a[1], b[0], b[1]],
            radius: width / 2.0,
            outline: 0.0,
            softness: 0.0,
            kind: LINE,
            from: color,
            to: color,
            extra: [0.0; 4],
        }
    }

    pub fn dot(at: Vec2, radius: f32, color: Color) -> Self {
        Self::line(at, at, radius * 2.0, color)
    }

    pub fn rect(center: Vec2, half: Vec2, radius: f32, color: Color) -> Self {
        Self {
            geo: [center[0], center[1], half[0], half[1]],
            radius,
            kind: RECT,
            ..Self::line(center, center, 0.0, color)
        }
    }

    /// Part of a ring with round ends, `width` wide. `middle` is the angle it is centered on and
    /// `half` how far it reaches to each side, in radians, clockwise from the right.
    pub fn arc(center: Vec2, radius: f32, width: f32, middle: f32, half: f32, color: Color) -> Self {
        Self {
            geo: [center[0], center[1], radius, 0.0],
            kind: ARC,
            extra: [middle, half, 0.0, 0.0],
            ..Self::line(center, center, width, color)
        }
    }

    pub fn image(center: Vec2, half: f32, layer: usize) -> Self {
        let extra = [layer as f32, 0.0, 0.0, 0.0];
        Self { kind: IMAGE, extra, ..Self::rect(center, [half; 2], 0.0, white(1.0)) }
    }

    /// `place` is the corner and size within the glyph texture, in pixels.
    pub fn glyph(center: Vec2, half: Vec2, place: [f32; 4], color: Color) -> Self {
        Self { kind: GLYPH, extra: place, ..Self::rect(center, half, 0.0, color) }
    }

    pub fn outline(self, width: f32) -> Self {
        Self { outline: width, ..self }
    }

    pub fn soft(self, softness: f32) -> Self {
        Self { softness, ..self }
    }

    pub fn blend(self, mode: Blend) -> Self {
        Self { kind: self.kind % MODES + mode as u8 as f32 * MODES, ..self }
    }

    pub fn mode(&self) -> Blend {
        [Blend::Over, Blend::Merged, Blend::Erase][(self.kind / MODES) as usize]
    }

    fn form(&self) -> f32 {
        self.kind % MODES
    }

    /// Is `geo` a center and half a size, rather than two end points?
    pub fn is_box(&self) -> bool {
        [RECT, IMAGE, GLYPH].contains(&self.form())
    }

    /// How far `p` is outside the shape; negative inside. Ignores `outline`.
    pub fn distance(&self, p: Vec2) -> f32 {
        let [x, y, z, w] = self.geo;
        let (px, py) = (p[0] - x, p[1] - y);
        if self.is_box() {
            let q = [px.abs() - z + self.radius, py.abs() - w + self.radius];
            return q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - self.radius;
        }
        if self.form() == ARC {
            let (sin, cos) = self.extra[0].sin_cos();
            let (along, across) = (px * cos + py * sin, (py * cos - px * sin).abs());
            let (es, ec) = self.extra[1].sin_cos();
            let past_end = ec * across > es * along;
            let d = if past_end { (across - es * z).hypot(along - ec * z) } else { (px.hypot(py) - z).abs() };
            return d - self.radius;
        }
        let (bx, by) = (z - x, w - y);
        let h = ((px * bx + py * by) / (bx * bx + by * by).max(1e-6)).clamp(0.0, 1.0);
        (px - bx * h).hypot(py - by * h) - self.radius
    }

    /// The corners of the box around the shape.
    fn bounds(&self) -> (Vec2, Vec2) {
        let ([x, y, z, w], r) = (self.geo, self.radius);
        if self.is_box() {
            ([x - z, y - w], [x + z, y + w])
        } else if self.form() == ARC {
            ([x - z - r, y - z - r], [x + z + r, y + z + r])
        } else {
            ([x.min(z) - r, y.min(w) - r], [x.max(z) + r, y.max(w) + r])
        }
    }

    /// Is `geo` two end points?
    pub fn is_line(&self) -> bool {
        self.form() == LINE
    }

    pub fn color(self, color: Color) -> Self {
        Self { from: color, to: color, ..self }
    }

    /// Moves the edge outwards.
    pub fn grown(mut self, by: f32) -> Self {
        if self.is_box() {
            self.geo[2] += by;
            self.geo[3] += by;
        }
        self.radius = (self.radius + by).max(0.0);
        self
    }

    /// Scale by `k` around the origin.
    pub fn scaled(mut self, k: f32) -> Self {
        self.geo = self.geo.map(|v| v * k);
        self.radius *= k;
        self.outline *= k;
        self.softness *= k;
        self
    }

    /// The edge of a rounded rectangle or arc as a polygon, moved outwards by `grow`.
    pub fn polygon(&self, grow: f32) -> Vec<Vec2> {
        use std::f32::consts::{FRAC_PI_2, PI};
        const STEPS: usize = 16;
        let [x, y, z, w] = self.geo;
        let r = (self.radius + grow).max(0.0);
        let sweep = |center: Vec2, radius: f32, from: f32, by: f32, steps: usize| {
            (0..=steps).map(move |i| {
                let (sin, cos) = (from + by * i as f32 / steps as f32).sin_cos();
                [center[0] + radius * cos, center[1] + radius * sin]
            })
        };
        if self.form() == ARC {
            let [middle, half, ..] = self.extra;
            let (a, b) = (middle - half, middle + half);
            let end = |angle: f32| [x + z * angle.cos(), y + z * angle.sin()];
            return sweep([x, y], z + r, a, 2.0 * half, STEPS * 4)
                .chain(sweep(end(b), r, b, PI, STEPS))
                .chain(sweep([x, y], z - r, b, -2.0 * half, STEPS * 4))
                .chain(sweep(end(a), r, a + PI, PI, STEPS))
                .collect();
        }
        let (dx, dy) = ((z - self.radius).max(0.0), (w - self.radius).max(0.0));
        [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
            .into_iter()
            .enumerate()
            .flat_map(|(i, (sx, sy))| {
                sweep([x + sx * dx, y + sy * dy], r, FRAC_PI_2 * i as f32, FRAC_PI_2, STEPS)
            })
            .collect()
    }

    /// A box or an arc, as boxes that cover it. An arc becomes short straight pieces and two round ends.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn boxes(&self) -> Vec<RoundBox> {
        const PIECES: usize = 32;
        let ([x, y, z, w], radius) = (self.geo, self.radius);
        if self.form() != ARC {
            return vec![RoundBox { center: [x, y], half: [z, w], radius: radius.min(z).min(w), angle: 0.0 }];
        }
        let [middle, half, ..] = self.extra;
        let on = |angle: f32| [x + z * angle.cos(), y + z * angle.sin()];
        let end = |angle| RoundBox { center: on(angle), half: [radius; 2], radius, angle: 0.0 };
        let step = 2.0 * half / PIECES as f32;
        let length = (z + radius) * (step / 2.0).tan() + 0.2;
        let piece = |i: usize| {
            let angle = middle - half + step * (i as f32 + 0.5);
            RoundBox { center: on(angle), half: [radius, length], radius: 0.0, angle }
        };
        let ends = [end(middle - half), end(middle + half)];
        (0..PIECES).map(piece).chain(ends).collect()
    }

    pub fn gradient(self, to: Color) -> Self {
        Self { to, ..self }
    }

    pub fn fade(mut self, alpha: f32) -> Self {
        self.from[3] *= alpha;
        self.to[3] *= alpha;
        self
    }
}

pub const fn rgb(hex: u32) -> Color {
    [((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, 1.0]
}

pub const fn white(alpha: f32) -> Color {
    [1.0, 1.0, 1.0, alpha]
}

/// Draw shapes on the CPU, for the images the system wants from us: the tray icon, mouse cursors and
/// the outline of the glass on macOS. Mirrors shader.wgsl, except that images are left out and glyphs
/// are boxes. Returns RGBA rows with straight (not premultiplied) alpha.
pub fn rasterize(shapes: &[Shape], width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for i in 0..width * height {
        let p = [(i % width) as f32 + 0.5, (i / width) as f32 + 0.5];
        let mut pixel = [0.0f32; 4];
        for s in shapes.iter().filter(|s| s.form() != IMAGE) {
            let mut d = s.distance(p);
            if s.outline > 0.0 {
                d = d.abs() - s.outline / 2.0;
            }
            let cover = (0.5 - d / s.softness.max(1.0)).clamp(0.0, 1.0);
            if cover == 0.0 {
                continue;
            }
            let (lo, hi) = s.bounds();
            let t: f32 = (0..2).map(|k| (p[k] - lo[k]) / (hi[k] - lo[k]).max(1e-6)).sum::<f32>() / 2.0;
            let color: Color = std::array::from_fn(|k| s.from[k] + (s.to[k] - s.from[k]) * t.clamp(0.0, 1.0));
            let a = color[3] * cover;
            for k in 0..4 {
                let source = if k == 3 { a } else { color[k] * a };
                pixel[k] = match s.mode() {
                    Blend::Over => source + pixel[k] * (1.0 - a),
                    Blend::Merged => pixel[k].max(source),
                    Blend::Erase => pixel[k] * (1.0 - a),
                };
            }
        }
        let a = pixel[3].max(1e-6);
        out.extend([pixel[0] / a, pixel[1] / a, pixel[2] / a, pixel[3]].map(|v| (v * 255.0).round() as u8));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygons_follow_the_edge() {
        let color = white(1.0);
        for shape in [
            Shape::rect([50.0, 40.0], [30.0, 20.0], 12.0, color),
            Shape::rect([50.0, 40.0], [25.0, 25.0], 25.0, color),
            Shape::arc([50.0, 40.0], 60.0, 20.0, 1.2, 1.7, color),
            Shape::arc([50.0, 40.0], 60.0, 20.0, -1.6, 0.4, color),
        ] {
            for grow in [-2.0, 0.0, 5.0] {
                for p in shape.polygon(grow) {
                    assert!((shape.distance(p) - grow).abs() < 0.05, "{shape:?} {grow} {p:?}");
                }
            }
        }
    }

    #[test]
    fn erasing_removes_only_what_is_below() {
        let line = |y: f32| Shape::line([2.0, y], [18.0, y], 4.0, white(1.0));
        let eraser = Shape::line([10.0, 0.0], [10.0, 20.0], 4.0, white(1.0)).blend(Blend::Erase);
        let pixels = rasterize(&[line(5.0), eraser, line(15.0)], 20, 20);
        let alpha = |x: usize, y: usize| pixels[(y * 20 + x) * 4 + 3];
        assert_eq!((alpha(4, 5), alpha(10, 5), alpha(10, 15)), (255, 0, 255));
    }
}
