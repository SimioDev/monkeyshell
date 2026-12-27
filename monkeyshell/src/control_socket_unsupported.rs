#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use monkeyshell_platform::PlatformError;

pub use crate::control_request::ControlRequest;

pub struct ControlSocketServer {
    pub requests: Receiver<ControlRequest>,
}

impl ControlSocketServer {
    pub fn spawn() -> std::io::Result<ControlSocketServer> {
        Err(PlatformError::Unsupported("control socket").into())
    }

    pub fn spawn_at(_socket_path: PathBuf) -> std::io::Result<ControlSocketServer> {
        Err(PlatformError::Unsupported("control socket").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_control_socket_reports_unsupported() {
        let err = ControlSocketServer::spawn().err().unwrap();
        assert_eq!(err.kind(), std::io::ErrorKind::Unsupported);
    }
}
