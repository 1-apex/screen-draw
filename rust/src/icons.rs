//! Pictures that the system wants from us as pixels: the tray icon and mouse cursors.

use crate::shape::{Color, Shape, Vec2, rasterize, rgb, white};

/// The app's own icon as RGBA pixels, for the tray.
pub fn app_icon(size: u32) -> Vec<u8> {
    let (mid, unit) = (size as f32 / 2.0, size as f32 / 24.0);
    let mut shapes =
        vec![Shape::rect([mid, mid], [11.0 * unit; 2], 5.5 * unit, rgb(0x7b5cff)).gradient(rgb(0x2f8bff))];
    // A pencil, on a 24x24 grid.
    const OUTLINE: [Vec2; 6] = [[4.8, 19.2], [6.0, 14.6], [15.6, 5.0], [19.0, 8.4], [9.4, 18.0], [4.8, 19.2]];
    let at = |p: Vec2| p.map(|v| mid + (v - 12.0) * unit * 0.86);
    shapes.extend(OUTLINE.windows(2).map(|w| Shape::line(at(w[0]), at(w[1]), 1.7 * unit, white(1.0))));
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
