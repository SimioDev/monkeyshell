#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PixelLayout {
    Rgba8,
    Bgra8,
    Rgb10A2,
    Rgba16Float,
}

impl PixelLayout {
    pub(crate) fn from_format(format: wgpu::TextureFormat) -> Option<PixelLayout> {
        match format {
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => Some(PixelLayout::Rgba8),
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => Some(PixelLayout::Bgra8),
            wgpu::TextureFormat::Rgb10a2Unorm => Some(PixelLayout::Rgb10A2),
            wgpu::TextureFormat::Rgba16Float => Some(PixelLayout::Rgba16Float),
            _ => None,
        }
    }

    pub(crate) fn bytes_per_pixel(self) -> u32 {
        match self {
            PixelLayout::Rgba16Float => 8,
            _ => 4,
        }
    }
}

fn half_to_unit_byte(bits: u16) -> u8 {
    let sign = bits >> 15;
    let exp = ((bits >> 10) & 0x1F) as i32;
    let frac = (bits & 0x3FF) as f32;
    let value = match exp {
        0 => frac / 1024.0 * 2f32.powi(-14),
        31 => {
            if frac == 0.0 {
                f32::INFINITY
            } else {
                0.0
            }
        }
        _ => (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    };
    let value = if sign == 1 { -value } else { value };
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

pub(crate) fn padded_bytes_per_row(width: u32, bytes_per_pixel: u32) -> u32 {
    let unpadded = width * bytes_per_pixel;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    unpadded.div_ceil(align) * align
}

pub(crate) fn frame_from_padded(
    data: &[u8],
    width: u32,
    height: u32,
    padded_row: u32,
    layout: PixelLayout,
    premultiplied: bool,
) -> CapturedFrame {
    let bpp = layout.bytes_per_pixel() as usize;
    let row_bytes = width as usize * bpp;
    let mut rgba = Vec::with_capacity(width as usize * 4 * height as usize);
    for row in 0..height as usize {
        let start = row * padded_row as usize;
        let Some(line) = data.get(start..start + row_bytes) else {
            break;
        };
        for px in line.chunks_exact(bpp) {
            let (r, g, b, a) = match layout {
                PixelLayout::Rgba8 => (px[0], px[1], px[2], px[3]),
                PixelLayout::Bgra8 => (px[2], px[1], px[0], px[3]),
                PixelLayout::Rgb10A2 => {
                    let v = u32::from_le_bytes([px[0], px[1], px[2], px[3]]);
                    let c = |shift: u32| (((v >> shift) & 0x3FF) * 255 / 1023) as u8;
                    (c(0), c(10), c(20), ((v >> 30) * 85) as u8)
                }
                PixelLayout::Rgba16Float => {
                    let h = |i: usize| half_to_unit_byte(u16::from_le_bytes([px[i * 2], px[i * 2 + 1]]));
                    (h(0), h(1), h(2), h(3))
                }
            };
            if premultiplied && a != 0 && a != 255 {
                let un = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
                rgba.extend_from_slice(&[un(r), un(g), un(b), a]);
            } else {
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
    }
    CapturedFrame { width, height, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padded_row_is_aligned_to_the_copy_requirement() {
        assert_eq!(padded_bytes_per_row(1, 4), 256);
        assert_eq!(padded_bytes_per_row(64, 4), 256);
        assert_eq!(padded_bytes_per_row(65, 4), 512);
        assert_eq!(padded_bytes_per_row(33, 8), 512);
    }

    #[test]
    fn padding_is_stripped_and_bgra_is_swapped_to_rgba() {
        let padded = padded_bytes_per_row(2, 4) as usize;
        let mut data = vec![0u8; padded * 2];
        data[0..8].copy_from_slice(&[3, 2, 1, 255, 6, 5, 4, 255]);
        data[padded..padded + 8].copy_from_slice(&[9, 8, 7, 255, 12, 11, 10, 255]);
        let frame = frame_from_padded(&data, 2, 2, padded as u32, PixelLayout::Bgra8, false);
        assert_eq!(frame.rgba, vec![1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]);
    }

    #[test]
    fn rgba_passes_through_and_premultiplied_alpha_is_undone() {
        let padded = padded_bytes_per_row(1, 4) as usize;
        let mut data = vec![0u8; padded];
        data[0..4].copy_from_slice(&[50, 100, 25, 128]);
        let straight = frame_from_padded(&data, 1, 1, padded as u32, PixelLayout::Rgba8, false);
        assert_eq!(straight.rgba, vec![50, 100, 25, 128]);
        let un = frame_from_padded(&data, 1, 1, padded as u32, PixelLayout::Rgba8, true);
        assert_eq!(un.rgba, vec![100, 199, 50, 128]);
    }

    #[test]
    fn a_short_buffer_yields_a_truncated_frame_instead_of_panicking() {
        let frame = frame_from_padded(&[0u8; 4], 4, 4, 256, PixelLayout::Rgba8, false);
        assert!(frame.rgba.len() < 4 * 4 * 4);
    }

    #[test]
    fn half_floats_and_packed_formats_decode_to_bytes() {
        assert_eq!(half_to_unit_byte(0x3C00), 255);
        assert_eq!(half_to_unit_byte(0x0000), 0);
        assert_eq!(half_to_unit_byte(0x3800), 128);
        assert_eq!(half_to_unit_byte(0xBC00), 0);
        let mut data = vec![0u8; 256];
        data[0..8].copy_from_slice(&[0x00, 0x3C, 0x00, 0x38, 0x00, 0x00, 0x00, 0x3C]);
        let frame = frame_from_padded(&data, 1, 1, 256, PixelLayout::Rgba16Float, false);
        assert_eq!(frame.rgba, vec![255, 128, 0, 255]);
        let v: u32 = 1023 | (3 << 30);
        let mut packed = vec![0u8; 256];
        packed[0..4].copy_from_slice(&v.to_le_bytes());
        let frame = frame_from_padded(&packed, 1, 1, 256, PixelLayout::Rgb10A2, false);
        assert_eq!(frame.rgba, vec![255, 0, 0, 255]);
    }
}
