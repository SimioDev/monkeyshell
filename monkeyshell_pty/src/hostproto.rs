pub const PROTOCOL_VERSION: u8 = 1;
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientFrame {
    Hello { version: u8, rows: u16, cols: u16 },
    Input(Vec<u8>),
    Resize { rows: u16, cols: u16 },
    Kill,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostFrame {
    Hello { version: u8, pid: u32, rows: u16, cols: u16 },
    Output(Vec<u8>),
    Status { fg_pgid: Option<i32> },
    Exited { raw_status: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    TooLarge,
    Unknown(u8),
    Truncated,
}

fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

impl ClientFrame {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            ClientFrame::Hello { version, rows, cols } => {
                let mut payload = vec![*version];
                payload.extend_from_slice(&rows.to_le_bytes());
                payload.extend_from_slice(&cols.to_le_bytes());
                frame(1, &payload)
            }
            ClientFrame::Input(bytes) => frame(2, bytes),
            ClientFrame::Resize { rows, cols } => {
                let mut payload = rows.to_le_bytes().to_vec();
                payload.extend_from_slice(&cols.to_le_bytes());
                frame(3, &payload)
            }
            ClientFrame::Kill => frame(4, &[]),
        }
    }

    fn decode(kind: u8, payload: &[u8]) -> Result<ClientFrame, FrameError> {
        match kind {
            1 if payload.len() == 5 => Ok(ClientFrame::Hello {
                version: payload[0],
                rows: u16::from_le_bytes([payload[1], payload[2]]),
                cols: u16::from_le_bytes([payload[3], payload[4]]),
            }),
            2 => Ok(ClientFrame::Input(payload.to_vec())),
            3 if payload.len() == 4 => Ok(ClientFrame::Resize {
                rows: u16::from_le_bytes([payload[0], payload[1]]),
                cols: u16::from_le_bytes([payload[2], payload[3]]),
            }),
            4 if payload.is_empty() => Ok(ClientFrame::Kill),
            1 | 3 | 4 => Err(FrameError::Truncated),
            other => Err(FrameError::Unknown(other)),
        }
    }
}

impl HostFrame {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            HostFrame::Hello { version, pid, rows, cols } => {
                let mut payload = vec![*version];
                payload.extend_from_slice(&pid.to_le_bytes());
                payload.extend_from_slice(&rows.to_le_bytes());
                payload.extend_from_slice(&cols.to_le_bytes());
                frame(1, &payload)
            }
            HostFrame::Output(bytes) => frame(2, bytes),
            HostFrame::Status { fg_pgid } => {
                let mut payload = vec![u8::from(fg_pgid.is_some())];
                payload.extend_from_slice(&fg_pgid.unwrap_or(0).to_le_bytes());
                frame(3, &payload)
            }
            HostFrame::Exited { raw_status } => frame(4, &raw_status.to_le_bytes()),
        }
    }

    fn decode(kind: u8, payload: &[u8]) -> Result<HostFrame, FrameError> {
        match kind {
            1 if payload.len() == 9 => Ok(HostFrame::Hello {
                version: payload[0],
                pid: u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]),
                rows: u16::from_le_bytes([payload[5], payload[6]]),
                cols: u16::from_le_bytes([payload[7], payload[8]]),
            }),
            2 => Ok(HostFrame::Output(payload.to_vec())),
            3 if payload.len() == 5 => {
                let group = i32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
                Ok(HostFrame::Status { fg_pgid: (payload[0] == 1).then_some(group) })
            }
            4 if payload.len() == 4 => Ok(HostFrame::Exited {
                raw_status: i32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]),
            }),
            1 | 3 | 4 => Err(FrameError::Truncated),
            other => Err(FrameError::Unknown(other)),
        }
    }
}

#[derive(Default)]
pub struct FrameBuffer {
    bytes: Vec<u8>,
}

impl FrameBuffer {
    pub fn push(&mut self, data: &[u8]) {
        self.bytes.extend_from_slice(data);
    }

    pub fn buffered(&self) -> usize {
        self.bytes.len()
    }

    fn take(&mut self) -> Result<Option<(u8, Vec<u8>)>, FrameError> {
        if self.bytes.len() < 5 {
            return Ok(None);
        }
        let kind = self.bytes[0];
        let len = u32::from_le_bytes([self.bytes[1], self.bytes[2], self.bytes[3], self.bytes[4]]) as usize;
        if len > MAX_FRAME_BYTES {
            return Err(FrameError::TooLarge);
        }
        if self.bytes.len() < 5 + len {
            return Ok(None);
        }
        let payload = self.bytes[5..5 + len].to_vec();
        self.bytes.drain(..5 + len);
        Ok(Some((kind, payload)))
    }

    pub fn next_client(&mut self) -> Result<Option<ClientFrame>, FrameError> {
        match self.take()? {
            Some((kind, payload)) => ClientFrame::decode(kind, &payload).map(Some),
            None => Ok(None),
        }
    }

    pub fn next_host(&mut self) -> Result<Option<HostFrame>, FrameError> {
        match self.take()? {
            Some((kind, payload)) => HostFrame::decode(kind, &payload).map(Some),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_frames_round_trip() {
        let frames = [
            ClientFrame::Hello { version: PROTOCOL_VERSION, rows: 24, cols: 80 },
            ClientFrame::Input(b"ls -l\r".to_vec()),
            ClientFrame::Input(Vec::new()),
            ClientFrame::Resize { rows: 50, cols: 200 },
            ClientFrame::Kill,
        ];
        let mut buffer = FrameBuffer::default();
        for frame in &frames {
            buffer.push(&frame.encode());
        }
        for frame in &frames {
            assert_eq!(buffer.next_client().unwrap().as_ref(), Some(frame));
        }
        assert_eq!(buffer.next_client().unwrap(), None);
    }

    #[test]
    fn host_frames_round_trip() {
        let frames = [
            HostFrame::Hello { version: PROTOCOL_VERSION, pid: 4242, rows: 24, cols: 80 },
            HostFrame::Output(vec![0, 1, 2, 255, 0x1b]),
            HostFrame::Status { fg_pgid: Some(-7) },
            HostFrame::Status { fg_pgid: None },
            HostFrame::Exited { raw_status: 256 },
        ];
        let mut buffer = FrameBuffer::default();
        for frame in &frames {
            buffer.push(&frame.encode());
        }
        for frame in &frames {
            assert_eq!(buffer.next_host().unwrap().as_ref(), Some(frame));
        }
    }

    #[test]
    fn frames_split_at_any_byte_are_reassembled() {
        let encoded = HostFrame::Output(b"hello world".to_vec()).encode();
        for split in 0..encoded.len() {
            let mut buffer = FrameBuffer::default();
            buffer.push(&encoded[..split]);
            assert_eq!(buffer.next_host().unwrap(), None);
            buffer.push(&encoded[split..]);
            assert_eq!(buffer.next_host().unwrap(), Some(HostFrame::Output(b"hello world".to_vec())));
        }
    }

    #[test]
    fn an_oversized_frame_is_rejected_without_allocating_it() {
        let mut buffer = FrameBuffer::default();
        let mut header = vec![2u8];
        header.extend_from_slice(&((MAX_FRAME_BYTES as u32) + 1).to_le_bytes());
        buffer.push(&header);
        assert_eq!(buffer.next_host(), Err(FrameError::TooLarge));
    }

    #[test]
    fn unknown_and_malformed_frames_are_errors_not_panics() {
        let mut buffer = FrameBuffer::default();
        buffer.push(&frame(99, b"x"));
        assert_eq!(buffer.next_host(), Err(FrameError::Unknown(99)));
        let mut buffer = FrameBuffer::default();
        buffer.push(&frame(3, b"ab"));
        assert_eq!(buffer.next_host(), Err(FrameError::Truncated));
        let mut buffer = FrameBuffer::default();
        buffer.push(&frame(1, b"ab"));
        assert_eq!(buffer.next_client(), Err(FrameError::Truncated));
    }

    #[test]
    fn random_bytes_never_panic_the_decoder() {
        let mut seed = 0x1234_5678_u32;
        for _ in 0..200 {
            let mut buffer = FrameBuffer::default();
            let mut data = Vec::new();
            for _ in 0..64 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                data.push((seed >> 24) as u8);
            }
            buffer.push(&data);
            for _ in 0..8 {
                if buffer.next_host().is_err() || buffer.next_client().is_err() {
                    break;
                }
            }
        }
    }
}
