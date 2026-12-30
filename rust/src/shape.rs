//! The one thing the GPU draws. Built on the CPU in physical pixels.

use bytemuck::{Pod, Zeroable};

pub type Vec2 = [f32; 2];
pub type Color = [f32; 4];

/// Added to `kind`; must match shader.wgsl.
const MERGED: f32 = 10.0;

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
}

impl Shape {
    /// A line with round ends.
    pub fn line(a: Vec2, b: Vec2, width: f32, color: Color) -> Self {
        Self {
            geo: [a[0], a[1], b[0], b[1]],
            radius: width / 2.0,
            outline: 0.0,
            softness: 0.0,
            kind: 0.0,
            from: color,
            to: color,
        }
    }

    pub fn dot(at: Vec2, radius: f32, color: Color) -> Self {
        Self::line(at, at, radius * 2.0, color)
    }

    pub fn rect(center: Vec2, half: Vec2, radius: f32, color: Color) -> Self {
        Self {
            geo: [center[0], center[1], half[0], half[1]],
            radius,
            kind: 1.0,
            ..Self::line(center, center, 0.0, color)
        }
    }

    pub fn outline(self, width: f32) -> Self {
        Self { outline: width, ..self }
    }

    pub fn soft(self, softness: f32) -> Self {
        Self { softness, ..self }
    }

    /// Where shapes marked like this overlap, the stronger one wins instead of both adding up. See-through
    /// strokes need it: they are made of many overlapping pieces that must look like one.
    pub fn merged(self) -> Self {
        Self { kind: self.kind % MERGED + MERGED, ..self }
    }

    pub fn is_merged(&self) -> bool {
        self.kind >= MERGED
    }

    /// Distance from `p` to the middle of a line.
    pub fn distance(&self, p: Vec2) -> f32 {
        let [ax, ay, bx, by] = self.geo;
        let (pax, pay, bax, bay) = (p[0] - ax, p[1] - ay, bx - ax, by - ay);
        let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
        (pax - bax * h).hypot(pay - bay * h)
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

/// Draw shapes on the CPU, for the images the system wants from us: the tray icon and mouse cursors.
/// Mirrors shader.wgsl. Returns RGBA rows with straight (not premultiplied) alpha.
pub fn rasterize(shapes: &[Shape], width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for i in 0..width * height {
        let p = [(i % width) as f32 + 0.5, (i / width) as f32 + 0.5];
        let mut pixel = [0.0f32; 4];
        for s in shapes {
            let [x, y, z, w] = s.geo;
            let is_rect = s.kind % MERGED == 1.0;
            let (lo, hi) = if is_rect {
                ([x - z, y - w], [x + z, y + w])
            } else {
                ([x.min(z) - s.radius, y.min(w) - s.radius], [x.max(z) + s.radius, y.max(w) + s.radius])
            };
            let mut d = if is_rect {
                let q = [(p[0] - x).abs() - z + s.radius, (p[1] - y).abs() - w + s.radius];
                q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - s.radius
            } else {
                s.distance(p) - s.radius
            };
            if s.outline > 0.0 {
                d = d.abs() - s.outline / 2.0;
            }
            let cover = (0.5 - d / s.softness.max(1.0)).clamp(0.0, 1.0);
            let t: f32 = (0..2).map(|k| (p[k] - lo[k]) / (hi[k] - lo[k]).max(1e-6)).sum::<f32>() / 2.0;
            let color: Color = std::array::from_fn(|k| s.from[k] + (s.to[k] - s.from[k]) * t.clamp(0.0, 1.0));
            let a = color[3] * cover;
            for k in 0..4 {
                let source = if k == 3 { a } else { color[k] * a };
                pixel[k] = if s.is_merged() { pixel[k].max(source) } else { source + pixel[k] * (1.0 - a) };
            }
        }
        let a = pixel[3].max(1e-6);
        out.extend([pixel[0] / a, pixel[1] / a, pixel[2] / a, pixel[3]].map(|v| (v * 255.0).round() as u8));
    }
    out
}
