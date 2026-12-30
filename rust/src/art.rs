//! The 3D icons rendered by assets/icons/render.py, unpacked for the GPU.

macro_rules! icons {
    ($($name:ident $file:literal),* $(,)?) => {
        /// The number is the icon's layer in the texture.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Art { $($name),* }

        const FILES: &[&[u8]] =
            &[$(include_bytes!(concat!("../../assets/icons/256/", $file, ".png"))),*];
    };
}

icons! {
    Pen "pen",
    Highlighter "highlighter",
    Shapes "shapes",
    Text "text",
    Eraser "eraser",
    Laser "laser_pointer",
    Arrow "arrow",
    Line "line",
    Rect "rectangle",
    Circle "circle",
    Pixels "blur_redact",
    Wheel "color_wheel",
    Undo "undo",
    Clear "clear_canvas",
    Pin "pin_lock",
}

pub const SIZE: u32 = 256;
pub const LAYERS: u32 = FILES.len() as u32;
/// Halved until they are smaller than any icon on the screen.
pub const LEVELS: u32 = 5;

/// For every icon, the full picture followed by ever smaller ones, as the GPU wants them: RGBA with
/// premultiplied alpha.
pub fn pixels() -> Vec<u8> {
    let mut out = Vec::new();
    for file in FILES {
        let mut reader = png::Decoder::new(std::io::Cursor::new(file)).read_info().expect("a valid picture");
        let mut level = vec![0; reader.output_buffer_size().expect("a small picture")];
        reader.next_frame(&mut level).expect("a complete picture");
        for pixel in level.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        let mut size = SIZE as usize;
        out.extend_from_slice(&level);
        for _ in 1..LEVELS {
            size /= 2;
            level = halve(&level, size);
            out.extend_from_slice(&level);
        }
    }
    out
}

/// Every new pixel is the average of four.
fn halve(from: &[u8], size: usize) -> Vec<u8> {
    let row = size * 2 * 4;
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let at = y * 2 * row + x * 8;
            out.extend((at..at + 4).map(|i| {
                let sum: u16 = [i, i + 4, i + row, i + row + 4].into_iter().map(|i| u16::from(from[i])).sum();
                ((sum + 2) / 4) as u8
            }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_unpacks_to_all_its_sizes() {
        let bytes: u32 = (0..LEVELS).map(|l| (SIZE >> l).pow(2) * 4).sum();
        let pixels = pixels();
        assert_eq!(pixels.len() as u32, bytes * LAYERS);
        for icon in pixels.chunks(bytes as usize) {
            assert_eq!(icon[3], 0, "the corner is empty");
            assert!(icon.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|&c| c <= p[3])));
            let smallest = &icon[icon.len() - 16 * 16 * 4..];
            assert!(smallest.as_chunks::<4>().0.iter().any(|p| p[3] > 200));
        }
    }
}
