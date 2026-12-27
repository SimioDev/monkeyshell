#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

use serde_json::{Value, json};

use crate::cli::LaunchRequest;

const PROTOCOL_VERSION: u64 = 1;

pub const CODE_REJECTED: i64 = 4;
pub const CODE_NEW_INSTANCE: i64 = 5;

pub struct OpenRequest {
    pub request: LaunchRequest,
    pub reply: Sender<Value>,
}

pub struct SingleInstance {
    pub requests: Receiver<OpenRequest>,
}

#[derive(Debug)]
pub enum ClaimError {
    Busy,
    Unavailable,
}

#[derive(Debug)]
pub enum Forward {
    Done(Value),
    NoPrimary,
    Silent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Busy,
    Silent,
    Unavailable,
}

pub enum Outcome {
    Forwarded(Value),
    Primary(SingleInstance),
    Independent(Reason),
}

pub struct Rendezvous {
    dir: PathBuf,
}

pub fn default_dir() -> PathBuf {
    monkeyshell_platform::dirs::runtime_base_dir().join("monkeyshell")
}

pub fn success_reply(result: Value) -> Value {
    json!({"v": PROTOCOL_VERSION, "ok": true, "result": result})
}

pub fn error_reply(error: &str, code: i64) -> Value {
    json!({"v": PROTOCOL_VERSION, "ok": false, "error": error, "code": code})
}

impl Rendezvous {
    pub fn new(dir: PathBuf) -> Rendezvous {
        Rendezvous { dir }
    }

    pub fn claim(&self) -> Result<SingleInstance, ClaimError> {
        let _ = &self.dir;
        Err(ClaimError::Unavailable)
    }

    pub fn try_forward(&self, _request: &LaunchRequest) -> Forward {
        Forward::NoPrimary
    }

    pub fn join(&self, _request: &LaunchRequest) -> Outcome {
        Outcome::Independent(Reason::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_single_instance_support_every_start_is_independent() {
        let rendezvous = Rendezvous::new(default_dir());
        assert!(matches!(rendezvous.join(&LaunchRequest::default()), Outcome::Independent(Reason::Unavailable)));
        assert!(matches!(rendezvous.claim(), Err(ClaimError::Unavailable)));
    }
}
