//! Icons, drawn as shapes on a 24x24 grid so they stay sharp at any size.

use crate::ink::Tool;
use crate::shape::{Color, Shape, Vec2, rasterize, rgb, white};

/// Where an icon goes: its center and the size of one grid unit, in physical pixels.
pub struct Icon<'a> {
    pub out: &'a mut Vec<Shape>,
    pub center: Vec2,
    pub unit: f32,
    pub alpha: f32,
    pub fg: Color,
    pub accent: Color,
}

/// Turned 45 degrees around the center of the grid, for things held like a pen.
fn tilt(points: &[Vec2]) -> Vec<Vec2> {
    const S: f32 = std::f32::consts::FRAC_1_SQRT_2;
    points.iter().map(|[x, y]| [12.0 + (x + y) * S, 12.0 + (y - x) * S]).collect()
}

impl Icon<'_> {
    fn at(&self, p: Vec2) -> Vec2 {
        std::array::from_fn(|k| self.center[k] + (p[k] - 12.0) * self.unit)
    }

    fn dot(&mut self, p: Vec2, radius: f32, color: Color) {
        let dot = Shape::dot(self.at(p), radius * self.unit, color).fade(self.alpha);
        self.out.push(dot);
    }

    fn path(&mut self, points: &[Vec2], width: f32, color: Color) {
        for pair in points.windows(2) {
            let line = Shape::line(self.at(pair[0]), self.at(pair[1]), width * self.unit, color);
            self.out.push(line.fade(self.alpha));
        }
    }

    fn rect(&mut self, center: Vec2, half: Vec2, radius: f32, color: Color) -> Shape {
        let u = self.unit;
        Shape::rect(self.at(center), [half[0] * u, half[1] * u], radius * u, color).fade(self.alpha)
    }

    pub fn tool(&mut self, tool: Tool) {
        let (fg, accent) = (self.fg, self.accent);
        match tool {
            Tool::Pen => {
                self.path(&tilt(&[[-6.5, -2.8], [8.0, -2.8], [8.0, 2.8], [-6.5, 2.8]]), 1.6, fg);
                self.path(&tilt(&[[5.0, -2.8], [5.0, 2.8]]), 1.6, fg);
                self.path(&tilt(&[[-6.5, 2.8], [-11.0, 0.0], [-6.5, -2.8], [-6.5, 2.8]]), 1.6, accent);
            }
            Tool::Fading => {
                // A trail that thins out towards where it began.
                for i in 0..=14 {
                    let t = i as f32 / 14.0;
                    let p = [3.5 + 15.0 * t, 12.0 - 6.0 * (t * 6.0).sin()];
                    let color = [accent[0], accent[1], accent[2], accent[3] * (0.3 + 0.7 * t)];
                    self.dot(p, 0.8 + 1.4 * t, color);
                }
                self.dot([19.6, 13.7], 2.6, fg);
            }
            Tool::Highlighter => {
                let mut glow = accent;
                glow[3] = 0.5;
                let bar = self.rect([11.5, 20.5], [9.5, 2.0], 2.0, glow);
                self.out.push(bar);
                let body = [[-4.0, -4.0], [8.0, -4.0], [8.0, 4.0], [-4.0, 4.0], [-4.0, -4.0]];
                self.path(&tilt(&body), 1.6, fg);
                self.path(&tilt(&[[-6.0, -1.6], [-6.0, 1.6]]), 3.2, accent);
            }
            Tool::Line => {
                self.path(&[[5.5, 18.5], [18.5, 5.5]], 2.0, fg);
                self.dot([5.5, 18.5], 2.6, accent);
                self.dot([18.5, 5.5], 2.6, accent);
            }
            Tool::Arrow => {
                self.path(&[[5.0, 19.0], [18.0, 6.0]], 2.2, accent);
                self.path(&[[10.0, 6.0], [18.0, 6.0], [18.0, 14.0]], 2.2, fg);
            }
            Tool::Rect | Tool::Ellipse => {
                let radius = if tool == Tool::Rect { 2.5 } else { 6.5 };
                let fill = [accent[0], accent[1], accent[2], accent[3] * 0.28];
                let shape = self.rect([12.0, 12.0], [8.0, 6.5], radius, fill);
                self.out.push(shape);
                let edge = self.rect([12.0, 12.0], [8.0, 6.5], radius, fg).outline(1.9 * self.unit);
                self.out.push(edge);
            }
            Tool::Eraser => {
                self.path(&[[10.0, 20.5], [20.0, 20.5]], 1.6, [fg[0], fg[1], fg[2], fg[3] * 0.45]);
                self.path(&tilt(&[[-5.6, -1.8], [-5.6, 1.8]]), 5.0, fg);
                let body = [[-7.5, -4.0], [7.5, -4.0], [7.5, 4.0], [-7.5, 4.0], [-7.5, -4.0]];
                self.path(&tilt(&body), 1.6, fg);
            }
        }
    }

    /// Part of a circle, angles in degrees clockwise from the right.
    fn arc(&mut self, center: Vec2, radius: f32, from: f32, to: f32, width: f32) {
        let points: Vec<Vec2> = (0..=16)
            .map(|i| (from + (to - from) * i as f32 / 16.0).to_radians().sin_cos())
            .map(|(sin, cos)| [center[0] + radius * cos, center[1] + radius * sin])
            .collect();
        self.path(&points, width, self.fg);
    }

    pub fn undo(&mut self) {
        self.path(&[[5.5, 9.0], [14.0, 9.0]], 2.0, self.fg);
        self.arc([14.0, 14.0], 5.0, -90.0, 90.0, 2.0);
        self.path(&[[14.0, 19.0], [9.0, 19.0]], 2.0, self.fg);
        self.path(&[[9.0, 5.2], [5.2, 9.0], [9.0, 12.8]], 2.0, self.fg);
    }

    pub fn trash(&mut self) {
        self.path(&[[4.5, 7.0], [19.5, 7.0]], 1.8, self.fg);
        self.path(&[[9.5, 7.0], [9.5, 4.3], [14.5, 4.3], [14.5, 7.0]], 1.8, self.fg);
        self.path(&[[6.3, 7.0], [7.4, 20.0], [16.6, 20.0], [17.7, 7.0]], 1.8, self.fg);
        self.path(&[[10.3, 10.5], [10.3, 16.5]], 1.8, self.fg);
        self.path(&[[13.7, 10.5], [13.7, 16.5]], 1.8, self.fg);
    }

    pub fn hide(&mut self) {
        self.path(&[[12.0, 4.0], [12.0, 15.0]], 2.0, self.fg);
        self.path(&[[7.5, 10.5], [12.0, 15.0], [16.5, 10.5]], 2.0, self.fg);
        self.path(&[[5.0, 19.5], [19.0, 19.5]], 2.0, self.fg);
    }

    pub fn power(&mut self) {
        self.arc([12.0, 13.0], 7.0, -55.0, 235.0, 2.0);
        self.path(&[[12.0, 3.5], [12.0, 11.0]], 2.0, self.fg);
    }

    /// The draw-mode button's icon: a mouse pointer that turns into a pen as `t` goes from 0 to 1.
    pub fn mode(&mut self, t: f32) {
        const POINTER: [Vec2; 5] = [[7.5, 4.0], [7.5, 18.5], [11.2, 15.2], [14.0, 14.9], [18.0, 14.4]];
        const PEN: [Vec2; 5] = [[4.5, 19.5], [6.0, 14.5], [15.5, 5.0], [19.0, 8.5], [9.5, 18.0]];
        let mut points: Vec<Vec2> = (0..5)
            .map(|i| std::array::from_fn(|k| POINTER[i][k] + (PEN[i][k] - POINTER[i][k]) * t))
            .collect();
        points.push(points[0]);
        self.path(&points, 1.8, self.fg);
    }
}

/// The app's own icon as RGBA pixels, for the tray.
pub fn app_icon(size: u32) -> Vec<u8> {
    let (mid, unit) = (size as f32 / 2.0, size as f32 / 24.0);
    let mut shapes =
        vec![Shape::rect([mid, mid], [11.0 * unit; 2], 5.5 * unit, rgb(0x7b5cff)).gradient(rgb(0x2f8bff))];
    Icon {
        out: &mut shapes,
        center: [mid, mid],
        unit: unit * 0.78,
        alpha: 1.0,
        fg: white(1.0),
        accent: white(1.0),
    }
    .tool(Tool::Pen);
    rasterize(&shapes, size, size)
}

/// A mouse cursor showing the size and color of the brush: RGBA pixels and their width and height.
/// The dark halo keeps it visible on light apps.
pub fn ring_cursor(diameter: f32, color: Color, scale: f32) -> (Vec<u8>, u32) {
    let diameter = diameter.max(6.0 * scale);
    let size = (diameter + 6.0 * scale).ceil() as u32 | 1; // odd, so there is a middle pixel
    let middle = size as f32 / 2.0;
    let ring = |width: f32, color| {
        Shape::rect([middle; 2], [diameter / 2.0; 2], diameter / 2.0, color).outline(width * scale)
    };
    (rasterize(&[ring(3.0, [0.0, 0.0, 0.0, 0.6]), ring(1.5, color)], size, size), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_ring_is_hollow_and_has_the_brush_color() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let (pixels, size) = ring_cursor(20.0, red, 1.0);
        let pixel = |x: u32, y: u32| &pixels[((y * size + x) * 4) as usize..][..4];
        assert_eq!(pixel(size / 2, size / 2)[3], 0);
        assert_eq!(pixel(0, 0)[3], 0);
        let edge = pixel(size / 2 + 10, size / 2);
        assert!(edge[0] > 200 && edge[1] < 40 && edge[3] > 200, "{edge:?}");
    }

    #[test]
    fn the_app_icon_is_a_filled_tile_with_clear_corners() {
        let pixels = app_icon(32);
        assert_eq!(pixels.len(), 32 * 32 * 4);
        assert_eq!(pixels[3], 0);
        let edge = &pixels[(16 * 32 + 3) * 4..][..4];
        assert!(edge[3] == 255 && edge[2] > 200, "{edge:?}");
    }
}
