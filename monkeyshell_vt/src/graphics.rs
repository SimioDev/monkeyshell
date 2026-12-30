use std::collections::HashMap;
use std::io::Read;
use std::sync::Arc;

use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

pub const MAX_TRANSMISSION_BYTES: usize = 48 * 1024 * 1024;
pub const MAX_STORE_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_IMAGE_SIDE: u32 = 16384;
pub const MAX_PLACEMENTS: usize = 4096;

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

#[derive(Clone, Copy, PartialEq, Eq)]
enum ApcState {
    Ground,
    Escape,
    Introducer,
    Csi,
    Body,
    BodyEscape,
    Discard,
    DiscardEscape,
}

#[derive(Clone)]
pub(crate) struct ApcScanner {
    state: ApcState,
    buf: Vec<u8>,
    csi_param: u32,
    csi_plain: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ScanEvent {
    Graphics(Vec<u8>),
    EraseDisplay(u8),
}

impl Default for ApcScanner {
    fn default() -> Self {
        ApcScanner {
            state: ApcState::Ground,
            buf: Vec::new(),
            csi_param: 0,
            csi_plain: true,
        }
    }
}

impl ApcScanner {
    pub(crate) fn feed_byte(&mut self, byte: u8) -> Option<ScanEvent> {
        match self.state {
            ApcState::Ground => {
                if byte == 0x1b {
                    self.state = ApcState::Escape;
                }
                None
            }
            ApcState::Escape => {
                self.state = match byte {
                    b'_' => ApcState::Introducer,
                    b'[' => {
                        self.csi_param = 0;
                        self.csi_plain = true;
                        ApcState::Csi
                    }
                    0x1b => ApcState::Escape,
                    _ => ApcState::Ground,
                };
                None
            }
            ApcState::Csi => match byte {
                b'0'..=b'9' => {
                    self.csi_param = self.csi_param.saturating_mul(10).saturating_add((byte - b'0') as u32);
                    None
                }
                0x20..=0x3f => {
                    self.csi_plain = false;
                    None
                }
                0x1b => {
                    self.state = ApcState::Escape;
                    None
                }
                0x40..=0x7e => {
                    self.state = ApcState::Ground;
                    (byte == b'J' && self.csi_plain && (self.csi_param == 2 || self.csi_param == 3))
                        .then_some(ScanEvent::EraseDisplay(self.csi_param as u8))
                }
                _ => {
                    self.state = ApcState::Ground;
                    None
                }
            },
            ApcState::Introducer => {
                if byte == b'G' {
                    self.buf.clear();
                    self.state = ApcState::Body;
                } else if byte == 0x1b {
                    self.state = ApcState::Escape;
                } else {
                    self.state = ApcState::Ground;
                }
                None
            }
            ApcState::Body => {
                match byte {
                    0x1b => self.state = ApcState::BodyEscape,
                    0x18 | 0x1a => {
                        self.buf.clear();
                        self.state = ApcState::Ground;
                    }
                    other => {
                        if self.buf.len() >= MAX_TRANSMISSION_BYTES {
                            self.buf.clear();
                            self.state = ApcState::Discard;
                        } else {
                            self.buf.push(other);
                        }
                    }
                }
                None
            }
            ApcState::BodyEscape => {
                if byte == b'\\' {
                    self.state = ApcState::Ground;
                    return Some(ScanEvent::Graphics(std::mem::take(&mut self.buf)));
                }
                self.buf.clear();
                self.state = if byte == b'_' {
                    ApcState::Introducer
                } else {
                    ApcState::Ground
                };
                None
            }
            ApcState::Discard => {
                if byte == 0x1b {
                    self.state = ApcState::DiscardEscape;
                } else if byte == 0x18 || byte == 0x1a {
                    self.state = ApcState::Ground;
                }
                None
            }
            ApcState::DiscardEscape => {
                self.state = if byte == b'\\' {
                    ApcState::Ground
                } else {
                    ApcState::Discard
                };
                None
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Command {
    pub action: u8,
    pub format: u32,
    pub medium: u8,
    pub compression: u8,
    pub width: u32,
    pub height: u32,
    pub image_id: u32,
    pub image_number: u32,
    pub placement_id: u32,
    pub more: bool,
    pub quiet: u8,
    pub cols: u32,
    pub rows: u32,
    pub src_x: u32,
    pub src_y: u32,
    pub src_w: u32,
    pub src_h: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub z: i32,
    pub keep_cursor: bool,
    pub delete: u8,
    pub data: Vec<u8>,
}

impl Command {
    pub(crate) fn parse(payload: &[u8]) -> Command {
        let (control, data) = match payload.iter().position(|&byte| byte == b';') {
            Some(idx) => (&payload[..idx], &payload[idx + 1..]),
            None => (payload, &payload[payload.len()..]),
        };
        let mut command = Command {
            action: b't',
            format: 32,
            medium: b'd',
            data: data.to_vec(),
            ..Command::default()
        };
        for pair in control.split(|&byte| byte == b',') {
            if pair.len() < 3 || pair[1] != b'=' {
                continue;
            }
            let key = pair[0];
            let value = &pair[2..];
            let text = std::str::from_utf8(value).unwrap_or("");
            let number = text.parse::<i64>().unwrap_or(0);
            let unsigned = number.clamp(0, u32::MAX as i64) as u32;
            match key {
                b'a' => command.action = value[0],
                b'f' => command.format = unsigned,
                b't' => command.medium = value[0],
                b'o' => command.compression = value[0],
                b's' => command.width = unsigned,
                b'v' => command.height = unsigned,
                b'i' => command.image_id = unsigned,
                b'I' => command.image_number = unsigned,
                b'p' => command.placement_id = unsigned,
                b'm' => command.more = number == 1,
                b'q' => command.quiet = unsigned.min(2) as u8,
                b'c' => command.cols = unsigned,
                b'r' => command.rows = unsigned,
                b'x' => command.src_x = unsigned,
                b'y' => command.src_y = unsigned,
                b'w' => command.src_w = unsigned,
                b'h' => command.src_h = unsigned,
                b'X' => command.offset_x = unsigned,
                b'Y' => command.offset_y = unsigned,
                b'z' => command.z = number.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                b'C' => command.keep_cursor = number == 1,
                b'd' => command.delete = value[0],
                _ => {}
            }
        }
        command
    }
}

#[derive(Clone, Debug)]
pub struct Image {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub image_id: u32,
    pub placement_id: u32,
    pub line: i64,
    pub col: u16,
    pub cols: u16,
    pub rows: u16,
    pub src_x: u32,
    pub src_y: u32,
    pub src_w: u32,
    pub src_h: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub z: i32,
    pub alt_screen: bool,
}

pub(crate) struct PendingTransfer {
    command: Command,
    data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSize {
    pub width: u32,
    pub height: u32,
}

impl Default for CellSize {
    fn default() -> Self {
        CellSize { width: 8, height: 16 }
    }
}

#[derive(Default)]
pub(crate) struct GraphicsState {
    images: HashMap<u32, Image>,
    last_used: HashMap<u32, u64>,
    stored_bytes: usize,
    clock: u64,
    next_auto_id: u32,
    pending: Option<PendingTransfer>,
    pub(crate) placements: Vec<Placement>,
    pub(crate) cell: CellSize,
    pub(crate) revision: u64,
}

pub(crate) struct PlaceRequest {
    pub image_id: u32,
    pub placement_id: u32,
    pub cols: u32,
    pub rows: u32,
    pub src_x: u32,
    pub src_y: u32,
    pub src_w: u32,
    pub src_h: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub z: i32,
    pub keep_cursor: bool,
}

pub(crate) struct Outcome {
    pub reply: Option<Vec<u8>>,
    pub place: Option<PlaceRequest>,
    pub delete: Option<(u8, u32, u32)>,
}

impl Outcome {
    fn none() -> Outcome {
        Outcome {
            reply: None,
            place: None,
            delete: None,
        }
    }
}

fn reply_bytes(command: &Command, image_id: u32, result: &Result<(), String>) -> Option<Vec<u8>> {
    if command.image_id == 0 && command.image_number == 0 {
        return None;
    }
    let silent = match result {
        Ok(()) => command.quiet >= 1,
        Err(_) => command.quiet >= 2,
    };
    if silent {
        return None;
    }
    let mut out = b"\x1b_G".to_vec();
    out.extend_from_slice(format!("i={image_id}").as_bytes());
    if command.image_number != 0 {
        out.extend_from_slice(format!(",I={}", command.image_number).as_bytes());
    }
    if command.placement_id != 0 {
        out.extend_from_slice(format!(",p={}", command.placement_id).as_bytes());
    }
    out.push(b';');
    match result {
        Ok(()) => out.extend_from_slice(b"OK"),
        Err(message) => out.extend_from_slice(message.as_bytes()),
    }
    out.extend_from_slice(b"\x1b\\");
    Some(out)
}

fn decode_pixels(command: &Command, raw: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let inflated;
    let bytes: &[u8] = match command.compression {
        0 => raw,
        b'z' => {
            let mut out = Vec::new();
            let mut decoder = flate2::read::ZlibDecoder::new(raw).take(MAX_STORE_BYTES as u64);
            decoder
                .read_to_end(&mut out)
                .map_err(|_| "EINVAL:could not decompress the image data".to_string())?;
            inflated = out;
            &inflated
        }
        _ => return Err("EINVAL:unsupported compression".to_string()),
    };
    match command.format {
        24 | 32 => {
            let (width, height) = (command.width, command.height);
            if width == 0 || height == 0 || width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
                return Err("EINVAL:invalid image dimensions".to_string());
            }
            let channels = if command.format == 24 { 3usize } else { 4usize };
            let expected = (width as usize)
                .checked_mul(height as usize)
                .and_then(|pixels| pixels.checked_mul(channels))
                .ok_or_else(|| "EINVAL:invalid image dimensions".to_string())?;
            if bytes.len() != expected {
                return Err("EINVAL:the image data does not match its dimensions".to_string());
            }
            if channels == 4 {
                Ok((width, height, bytes.to_vec()))
            } else {
                let mut rgba = Vec::with_capacity(expected / 3 * 4);
                for pixel in bytes.as_chunks::<3>().0 {
                    rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
                }
                Ok((width, height, rgba))
            }
        }
        100 => decode_png(bytes),
        _ => Err("EINVAL:unsupported image format".to_string()),
    }
}

fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|_| "EBADPNG:could not read the PNG header".to_string())?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if width == 0 || height == 0 || width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err("EINVAL:invalid image dimensions".to_string());
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "EBADPNG:the PNG is too large".to_string())?;
    if size > MAX_STORE_BYTES {
        return Err("EBADPNG:the PNG is too large".to_string());
    }
    let mut buffer = vec![0u8; size];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|_| "EBADPNG:could not decode the PNG".to_string())?;
    buffer.truncate(frame.buffer_size());
    let rgba = match frame.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(buffer.len() / 3 * 4);
            for pixel in buffer.as_chunks::<3>().0 {
                out.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(buffer.len() * 4);
            for &gray in &buffer {
                out.extend_from_slice(&[gray, gray, gray, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(buffer.len() * 2);
            for pair in buffer.as_chunks::<2>().0 {
                out.extend_from_slice(&[pair[0], pair[0], pair[0], pair[1]]);
            }
            out
        }
        png::ColorType::Indexed => return Err("EBADPNG:unsupported PNG color type".to_string()),
    };
    if rgba.len() != width as usize * height as usize * 4 {
        return Err("EBADPNG:the PNG data is inconsistent".to_string());
    }
    Ok((width, height, rgba))
}

impl GraphicsState {
    pub(crate) fn handle(&mut self, payload: &[u8]) -> Outcome {
        let command = Command::parse(payload);
        if let Some(mut pending) = self.pending.take() {
            if pending.data.len() + command.data.len() > MAX_TRANSMISSION_BYTES {
                return Outcome::none();
            }
            pending.data.extend_from_slice(&command.data);
            if command.more {
                self.pending = Some(pending);
                return Outcome::none();
            }
            let finished = pending.command;
            let data = pending.data;
            return self.finish_transfer(finished, &data);
        }
        match command.action {
            b't' | b'T' | b'q' => {
                if command.medium != b'd' {
                    let result = Err("EINVAL:only direct transmission is supported".to_string());
                    let reply = reply_bytes(&command, command.image_id, &result);
                    return Outcome {
                        reply,
                        place: None,
                        delete: None,
                    };
                }
                if command.more {
                    let data = command.data.clone();
                    self.pending = Some(PendingTransfer { command, data });
                    return Outcome::none();
                }
                let data = command.data.clone();
                self.finish_transfer(command, &data)
            }
            b'p' => self.place_existing(command),
            b'd' => Outcome {
                reply: None,
                place: None,
                delete: Some((command.delete, command.image_id, command.placement_id)),
            },
            _ => Outcome::none(),
        }
    }

    fn finish_transfer(&mut self, command: Command, base64_data: &[u8]) -> Outcome {
        let decoded = BASE64
            .decode(base64_data)
            .map_err(|_| "EINVAL:the image data is not valid base64".to_string())
            .and_then(|raw| decode_pixels(&command, &raw));
        let (width, height, rgba) = match decoded {
            Ok(parts) => parts,
            Err(message) => {
                let result = Err(message);
                return Outcome {
                    reply: reply_bytes(&command, command.image_id, &result),
                    place: None,
                    delete: None,
                };
            }
        };
        if command.action == b'q' {
            let result = Ok(());
            return Outcome {
                reply: reply_bytes(&command, command.image_id, &result),
                place: None,
                delete: None,
            };
        }
        let id = self.store(command.image_id, width, height, rgba);
        let result = Ok(());
        let reply = reply_bytes(&command, id, &result);
        let place = (command.action == b'T').then_some(PlaceRequest {
            image_id: id,
            placement_id: command.placement_id,
            cols: command.cols,
            rows: command.rows,
            src_x: command.src_x,
            src_y: command.src_y,
            src_w: command.src_w,
            src_h: command.src_h,
            offset_x: command.offset_x,
            offset_y: command.offset_y,
            z: command.z,
            keep_cursor: command.keep_cursor,
        });
        Outcome {
            reply,
            place,
            delete: None,
        }
    }

    fn place_existing(&mut self, command: Command) -> Outcome {
        let id = if command.image_id != 0 {
            command.image_id
        } else {
            self.images
                .keys()
                .copied()
                .max_by_key(|id| self.last_used.get(id).copied().unwrap_or(0))
                .filter(|_| command.image_number != 0)
                .unwrap_or(0)
        };
        if !self.images.contains_key(&id) {
            let result = Err("ENOENT:image not found".to_string());
            return Outcome {
                reply: reply_bytes(&command, id, &result),
                place: None,
                delete: None,
            };
        }
        self.touch(id);
        let result = Ok(());
        Outcome {
            reply: reply_bytes(&command, id, &result),
            place: Some(PlaceRequest {
                image_id: id,
                placement_id: command.placement_id,
                cols: command.cols,
                rows: command.rows,
                src_x: command.src_x,
                src_y: command.src_y,
                src_w: command.src_w,
                src_h: command.src_h,
                offset_x: command.offset_x,
                offset_y: command.offset_y,
                z: command.z,
                keep_cursor: command.keep_cursor,
            }),
            delete: None,
        }
    }

    fn touch(&mut self, id: u32) {
        self.clock += 1;
        self.last_used.insert(id, self.clock);
    }

    fn store(&mut self, requested_id: u32, width: u32, height: u32, rgba: Vec<u8>) -> u32 {
        let id = if requested_id != 0 {
            requested_id
        } else {
            loop {
                self.next_auto_id = self.next_auto_id.wrapping_add(1).max(1) | 0x8000_0000;
                if !self.images.contains_key(&self.next_auto_id) {
                    break self.next_auto_id;
                }
            }
        };
        self.remove_image(id);
        let size = rgba.len();
        self.revision += 1;
        self.images.insert(
            id,
            Image {
                id,
                width,
                height,
                rgba: Arc::new(rgba),
                generation: self.revision,
            },
        );
        self.stored_bytes += size;
        self.touch(id);
        self.evict_over_quota(id);
        id
    }

    fn remove_image(&mut self, id: u32) {
        if let Some(old) = self.images.remove(&id) {
            self.stored_bytes = self.stored_bytes.saturating_sub(old.rgba.len());
            self.last_used.remove(&id);
            self.placements.retain(|placement| placement.image_id != id);
            self.revision += 1;
        }
    }

    fn evict_over_quota(&mut self, keep: u32) {
        while self.stored_bytes > MAX_STORE_BYTES {
            let victim = self
                .images
                .keys()
                .copied()
                .filter(|id| *id != keep)
                .min_by_key(|id| self.last_used.get(id).copied().unwrap_or(0));
            match victim {
                Some(id) => self.remove_image(id),
                None => break,
            }
        }
    }

    pub(crate) fn add_placement(&mut self, placement: Placement) {
        if placement.placement_id != 0 {
            self.placements.retain(|existing| {
                !(existing.image_id == placement.image_id && existing.placement_id == placement.placement_id)
            });
        }
        if self.placements.len() >= MAX_PLACEMENTS {
            self.placements.remove(0);
        }
        self.placements.push(placement);
        self.revision += 1;
    }

    pub(crate) fn image(&self, id: u32) -> Option<&Image> {
        self.images.get(&id)
    }

    pub(crate) fn delete(&mut self, mode: u8, image_id: u32, placement_id: u32, cursor_line: i64, cursor_col: u16) {
        let upper = mode.is_ascii_uppercase();
        let lower = mode.to_ascii_lowercase();
        let before = self.placements.len();
        match lower {
            0 | b'a' => self.placements.clear(),
            b'i' => self.placements.retain(|p| {
                !(p.image_id == image_id && (placement_id == 0 || p.placement_id == placement_id))
            }),
            b'c' => self.placements.retain(|p| {
                !(p.line <= cursor_line
                    && cursor_line < p.line + p.rows as i64
                    && p.col <= cursor_col
                    && cursor_col < p.col.saturating_add(p.cols))
            }),
            b'p' => self.placements.retain(|p| !(p.col == cursor_col && p.line == cursor_line)),
            b'x' => self.placements.retain(|p| {
                !(p.col <= cursor_col && cursor_col < p.col.saturating_add(p.cols))
            }),
            b'y' => self
                .placements
                .retain(|p| !(p.line <= cursor_line && cursor_line < p.line + p.rows as i64)),
            _ => {}
        }
        if upper {
            let used: std::collections::HashSet<u32> = self.placements.iter().map(|p| p.image_id).collect();
            let orphans: Vec<u32> = self.images.keys().copied().filter(|id| !used.contains(id)).collect();
            for id in orphans {
                self.remove_image(id);
            }
        }
        if self.placements.len() != before || upper {
            self.revision += 1;
        }
    }

    pub(crate) fn shift_lines(&mut self, dropped: i64) {
        for placement in &mut self.placements {
            placement.line -= dropped;
        }
        self.placements.retain(|placement| placement.line + placement.rows as i64 > 0);
        self.revision += 1;
    }

    pub(crate) fn erase_screen(&mut self, alt_screen: bool, from_line: Option<i64>) {
        let before = self.placements.len();
        self.placements.retain(|p| {
            p.alt_screen != alt_screen || from_line.is_some_and(|first| p.line + p.rows as i64 <= first)
        });
        if self.placements.len() != before {
            self.revision += 1;
        }
    }

    pub(crate) fn clear_alt_placements(&mut self) {
        let before = self.placements.len();
        self.placements.retain(|p| !p.alt_screen);
        if self.placements.len() != before {
            self.revision += 1;
        }
    }

    pub(crate) fn resolve_size(&self, request: &PlaceRequest) -> Option<(u16, u16)> {
        let image = self.images.get(&request.image_id)?;
        let cell = self.cell;
        let pixel_w = if request.src_w != 0 { request.src_w } else { image.width.saturating_sub(request.src_x) };
        let pixel_h = if request.src_h != 0 { request.src_h } else { image.height.saturating_sub(request.src_y) };
        let cell_w = cell.width.max(1);
        let cell_h = cell.height.max(1);
        let cols = if request.cols != 0 {
            request.cols
        } else if request.rows != 0 && pixel_h != 0 {
            (pixel_w as u64 * request.rows as u64 * cell_h as u64)
                .div_ceil(pixel_h as u64 * cell_w as u64)
                .max(1) as u32
        } else {
            (pixel_w + request.offset_x).div_ceil(cell_w).max(1)
        };
        let rows = if request.rows != 0 {
            request.rows
        } else if request.cols != 0 && pixel_w != 0 {
            (pixel_h as u64 * request.cols as u64 * cell_w as u64)
                .div_ceil(pixel_w as u64 * cell_h as u64)
                .max(1) as u32
        } else {
            (pixel_h + request.offset_y).div_ceil(cell_h).max(1)
        };
        Some((cols.min(u16::MAX as u32) as u16, rows.min(u16::MAX as u32) as u16))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut scanner = ApcScanner::default();
        bytes
            .iter()
            .filter_map(|&byte| match scanner.feed_byte(byte) {
                Some(ScanEvent::Graphics(payload)) => Some(payload),
                _ => None,
            })
            .collect()
    }

    fn erase_events(bytes: &[u8]) -> Vec<u8> {
        let mut scanner = ApcScanner::default();
        bytes
            .iter()
            .filter_map(|&byte| match scanner.feed_byte(byte) {
                Some(ScanEvent::EraseDisplay(mode)) => Some(mode),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn scanner_reports_full_and_scrollback_erase_only() {
        assert_eq!(erase_events(b"\x1b[H\x1b[2J\x1b[3J\x1b[J\x1b[1J\x1b[?2J\x1b[2;3J\x1b[22J"), vec![2, 3]);
    }

    #[test]
    fn scanner_erase_detection_survives_interrupted_sequences() {
        assert_eq!(erase_events(b"\x1b[2\x18\x1b[2J"), vec![2]);
        assert_eq!(erase_events(b"\x1b[2\x1b[3J"), vec![3]);
    }

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn scanner_extracts_one_graphics_apc() {
        assert_eq!(scan(b"abc\x1b_Ga=t,i=1;AAAA\x1b\\def"), vec![b"a=t,i=1;AAAA".to_vec()]);
    }

    #[test]
    fn scanner_ignores_other_apc_and_csi() {
        assert!(scan(b"\x1b_Xhello\x1b\\\x1b[31m").is_empty());
    }

    #[test]
    fn scanner_survives_split_input() {
        let mut scanner = ApcScanner::default();
        let mut found = Vec::new();
        for chunk in [&b"\x1b"[..], b"_G", b"i=2;QQ", b"==\x1b", b"\\"] {
            for &byte in chunk {
                if let Some(ScanEvent::Graphics(payload)) = scanner.feed_byte(byte) {
                    found.push(payload);
                }
            }
        }
        assert_eq!(found, vec![b"i=2;QQ==".to_vec()]);
    }

    #[test]
    fn scanner_cancels_on_can() {
        assert!(scan(b"\x1b_Gi=1;AAAA\x18tail\x1b\\").is_empty());
    }

    #[test]
    fn scanner_recovers_after_unterminated_oversized_payload() {
        let mut scanner = ApcScanner::default();
        for byte in b"\x1b_G" {
            scanner.feed_byte(*byte);
        }
        for _ in 0..(MAX_TRANSMISSION_BYTES + 10) {
            assert!(scanner.feed_byte(b'A').is_none());
        }
        assert!(scanner.feed_byte(0x1b).is_none());
        assert!(scanner.feed_byte(b'\\').is_none());
        let events: Vec<ScanEvent> = b"\x1b_Gi=1;QQ==\x1b\\".iter().filter_map(|&b| scanner.feed_byte(b)).collect();
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn command_parses_known_keys_and_ignores_garbage() {
        let command = Command::parse(b"a=T,f=100,i=7,p=3,c=10,r=4,z=-2,q=2,m=1,C=1,zz,=,k=;ZGF0YQ==");
        assert_eq!(command.action, b'T');
        assert_eq!(command.format, 100);
        assert_eq!(command.image_id, 7);
        assert_eq!(command.placement_id, 3);
        assert_eq!((command.cols, command.rows), (10, 4));
        assert_eq!(command.z, -2);
        assert_eq!(command.quiet, 2);
        assert!(command.more);
        assert!(command.keep_cursor);
        assert_eq!(command.data, b"ZGF0YQ==");
    }

    #[test]
    fn command_parse_never_panics_on_malformed_control() {
        for payload in [&b""[..], b";", b"a=", b"=,=", b"\xff\xfe=\xff;\xff", b"s=99999999999999999999,v=-5;"] {
            Command::parse(payload);
        }
    }

    fn rgba_payload(id: u32, width: u32, height: u32, extra: &str) -> Vec<u8> {
        let pixels = vec![200u8; (width * height * 4) as usize];
        format!("a=t,f=32,s={width},v={height},i={id}{extra};{}", b64(&pixels)).into_bytes()
    }

    #[test]
    fn rgba_transmission_is_stored_and_acknowledged() {
        let mut state = GraphicsState::default();
        let outcome = state.handle(&rgba_payload(5, 2, 3, ""));
        assert_eq!(outcome.reply.unwrap(), b"\x1b_Gi=5;OK\x1b\\".to_vec());
        let image = state.image(5).unwrap();
        assert_eq!((image.width, image.height), (2, 3));
        assert_eq!(image.rgba.len(), 24);
    }

    #[test]
    fn quiet_levels_suppress_replies() {
        let mut state = GraphicsState::default();
        assert!(state.handle(&rgba_payload(1, 1, 1, ",q=1")).reply.is_none());
        let bad = format!("a=t,f=32,s=9,v=9,i=2,q=1;{}", b64(b"xx")).into_bytes();
        assert!(state.handle(&bad).reply.is_some());
        let bad_quiet = format!("a=t,f=32,s=9,v=9,i=2,q=2;{}", b64(b"xx")).into_bytes();
        assert!(state.handle(&bad_quiet).reply.is_none());
    }

    #[test]
    fn transmission_without_id_gets_no_reply() {
        let mut state = GraphicsState::default();
        let payload = format!("a=t,f=32,s=1,v=1;{}", b64(&[1, 2, 3, 4])).into_bytes();
        assert!(state.handle(&payload).reply.is_none());
    }

    #[test]
    fn rgb_is_expanded_to_rgba() {
        let mut state = GraphicsState::default();
        let payload = format!("a=t,f=24,s=1,v=1,i=1;{}", b64(&[10, 20, 30])).into_bytes();
        state.handle(&payload);
        assert_eq!(state.image(1).unwrap().rgba.as_slice(), &[10, 20, 30, 255]);
    }

    #[test]
    fn mismatched_dimensions_report_an_error_and_store_nothing() {
        let mut state = GraphicsState::default();
        let payload = format!("a=t,f=32,s=4,v=4,i=9;{}", b64(&[0; 8])).into_bytes();
        let reply = state.handle(&payload).reply.unwrap();
        assert!(String::from_utf8_lossy(&reply).contains("EINVAL"));
        assert!(state.image(9).is_none());
    }

    #[test]
    fn oversized_dimensions_are_rejected_before_allocating() {
        let mut state = GraphicsState::default();
        let payload = format!("a=t,f=32,s=4000000000,v=4000000000,i=9;{}", b64(&[0; 8])).into_bytes();
        assert!(state.handle(&payload).reply.is_some());
        assert!(state.image(9).is_none());
    }

    #[test]
    fn invalid_base64_is_an_error() {
        let mut state = GraphicsState::default();
        let reply = state.handle(b"a=t,f=32,s=1,v=1,i=1;!!!!").reply.unwrap();
        assert!(String::from_utf8_lossy(&reply).contains("EINVAL"));
    }

    #[test]
    fn file_and_shared_memory_media_are_refused() {
        let mut state = GraphicsState::default();
        for medium in ["f", "t", "s"] {
            let payload = format!("a=t,f=100,t={medium},i=3;{}", b64(b"/etc/passwd")).into_bytes();
            let reply = state.handle(&payload).reply.unwrap();
            assert!(String::from_utf8_lossy(&reply).contains("EINVAL"));
        }
        assert!(state.image(3).is_none());
    }

    #[test]
    fn chunked_transmission_assembles_all_chunks() {
        let mut state = GraphicsState::default();
        let pixels = vec![7u8; 4 * 4 * 4];
        let encoded = b64(&pixels);
        let (first, rest) = encoded.split_at(32);
        let (second, third) = rest.split_at(32);
        assert!(state.handle(format!("a=t,f=32,s=4,v=4,i=11,m=1;{first}").as_bytes()).reply.is_none());
        assert!(state.handle(format!("m=1;{second}").as_bytes()).reply.is_none());
        let outcome = state.handle(format!("m=0;{third}").as_bytes());
        assert_eq!(outcome.reply.unwrap(), b"\x1b_Gi=11;OK\x1b\\".to_vec());
        assert_eq!(state.image(11).unwrap().rgba.len(), 64);
    }

    #[test]
    fn transmit_and_display_requests_a_placement() {
        let mut state = GraphicsState::default();
        let pixels = vec![1u8; 16 * 32 * 4];
        let payload = format!("a=T,f=32,s=16,v=32,i=4,p=2,c=3;{}", b64(&pixels)).into_bytes();
        let place = state.handle(&payload).place.unwrap();
        assert_eq!((place.image_id, place.placement_id, place.cols), (4, 2, 3));
        assert_eq!(state.resolve_size(&place), Some((3, 3)));
    }

    #[test]
    fn size_defaults_follow_the_cell_size() {
        let mut state = GraphicsState {
            cell: CellSize { width: 10, height: 20 },
            ..GraphicsState::default()
        };
        state.handle(&rgba_payload(1, 25, 45, ""));
        let request = PlaceRequest {
            image_id: 1,
            placement_id: 0,
            cols: 0,
            rows: 0,
            src_x: 0,
            src_y: 0,
            src_w: 0,
            src_h: 0,
            offset_x: 0,
            offset_y: 0,
            z: 0,
            keep_cursor: false,
        };
        assert_eq!(state.resolve_size(&request), Some((3, 3)));
    }

    #[test]
    fn display_of_unknown_image_reports_enoent() {
        let mut state = GraphicsState::default();
        let outcome = state.handle(b"a=p,i=99");
        assert!(String::from_utf8_lossy(&outcome.reply.unwrap()).contains("ENOENT"));
        assert!(outcome.place.is_none());
    }

    #[test]
    fn png_transmission_decodes_to_rgba() {
        let mut png_bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_bytes, 2, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[255, 0, 0, 0, 255, 0]).unwrap();
        }
        let mut state = GraphicsState::default();
        let payload = format!("a=t,f=100,i=1;{}", b64(&png_bytes)).into_bytes();
        state.handle(&payload);
        let image = state.image(1).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.rgba.as_slice(), &[255, 0, 0, 255, 0, 255, 0, 255]);
    }

    #[test]
    fn corrupt_png_is_an_error() {
        let mut state = GraphicsState::default();
        let payload = format!("a=t,f=100,i=1;{}", b64(b"not a png at all")).into_bytes();
        assert!(String::from_utf8_lossy(&state.handle(&payload).reply.unwrap()).contains("EBADPNG"));
    }

    #[test]
    fn zlib_compressed_rgba_is_inflated() {
        use std::io::Write;
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(&[9, 8, 7, 6]).unwrap();
        let compressed = encoder.finish().unwrap();
        let mut state = GraphicsState::default();
        let payload = format!("a=t,f=32,s=1,v=1,o=z,i=1;{}", b64(&compressed)).into_bytes();
        state.handle(&payload);
        assert_eq!(state.image(1).unwrap().rgba.as_slice(), &[9, 8, 7, 6]);
    }

    fn placement(image_id: u32, placement_id: u32, line: i64, col: u16) -> Placement {
        Placement {
            image_id,
            placement_id,
            line,
            col,
            cols: 4,
            rows: 2,
            src_x: 0,
            src_y: 0,
            src_w: 0,
            src_h: 0,
            offset_x: 0,
            offset_y: 0,
            z: 0,
            alt_screen: false,
        }
    }

    #[test]
    fn delete_all_and_by_image_and_by_position() {
        let mut state = GraphicsState::default();
        state.handle(&rgba_payload(1, 1, 1, ""));
        state.handle(&rgba_payload(2, 1, 1, ""));
        state.add_placement(placement(1, 0, 0, 0));
        state.add_placement(placement(2, 0, 5, 0));
        state.delete(b'i', 1, 0, 0, 0);
        assert_eq!(state.placements.len(), 1);
        assert!(state.image(1).is_some());
        state.delete(b'Y', 0, 0, 5, 0);
        assert!(state.placements.is_empty());
        assert!(state.image(2).is_none());
        assert!(state.image(1).is_none());
        state.handle(&rgba_payload(1, 1, 1, ""));
        state.add_placement(placement(1, 0, 0, 0));
        state.delete(b'a', 0, 0, 0, 0);
        assert!(state.placements.is_empty());
        assert!(state.image(1).is_some());
    }

    #[test]
    fn replacing_a_placement_id_keeps_only_the_new_one() {
        let mut state = GraphicsState::default();
        state.add_placement(placement(1, 7, 0, 0));
        state.add_placement(placement(1, 7, 9, 2));
        assert_eq!(state.placements.len(), 1);
        assert_eq!(state.placements[0].line, 9);
    }

    #[test]
    fn retransmitting_an_id_drops_its_old_placements() {
        let mut state = GraphicsState::default();
        state.handle(&rgba_payload(1, 1, 1, ""));
        state.add_placement(placement(1, 0, 0, 0));
        state.handle(&rgba_payload(1, 2, 2, ""));
        assert!(state.placements.is_empty());
    }

    #[test]
    fn placement_count_is_bounded() {
        let mut state = GraphicsState::default();
        for line in 0..(MAX_PLACEMENTS as i64 + 50) {
            state.add_placement(placement(1, 0, line, 0));
        }
        assert_eq!(state.placements.len(), MAX_PLACEMENTS);
        assert_eq!(state.placements[0].line, 50);
    }

    #[test]
    fn erase_screen_keeps_scrollback_placements_unless_asked() {
        let mut state = GraphicsState::default();
        state.add_placement(placement(1, 0, 0, 0));
        state.add_placement(placement(1, 0, 20, 0));
        let mut alt = placement(2, 0, 20, 0);
        alt.alt_screen = true;
        state.add_placement(alt);
        state.erase_screen(false, Some(10));
        assert_eq!(state.placements.iter().filter(|p| !p.alt_screen).count(), 1);
        assert_eq!(state.placements.iter().filter(|p| p.alt_screen).count(), 1);
        state.erase_screen(false, None);
        assert_eq!(state.placements.len(), 1);
    }

    #[test]
    fn alt_screen_placements_can_be_cleared_separately() {
        let mut state = GraphicsState::default();
        state.add_placement(placement(1, 0, 0, 0));
        let mut alt = placement(2, 0, 0, 0);
        alt.alt_screen = true;
        state.add_placement(alt);
        state.clear_alt_placements();
        assert_eq!(state.placements.len(), 1);
        assert_eq!(state.placements[0].image_id, 1);
    }
}
