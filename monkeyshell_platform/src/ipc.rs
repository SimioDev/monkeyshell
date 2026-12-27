use crate::PlatformError;

#[cfg(unix)]
pub fn current_uid() -> u32 {
    nix::unistd::Uid::current().as_raw()
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn peer_uid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};
    getsockopt(stream, PeerCredentials).ok().map(|creds| creds.uid())
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
pub fn peer_uid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    let result = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    (result == 0).then_some(uid)
}

pub fn is_same_user(peer_uid: Option<u32>, our_uid: u32) -> bool {
    peer_uid == Some(our_uid)
}

#[cfg(unix)]
pub fn peer_is_same_user(stream: &std::os::unix::net::UnixStream, our_uid: u32) -> bool {
    is_same_user(peer_uid(stream), our_uid)
}

pub fn unsupported() -> PlatformError {
    PlatformError::Unsupported("local ipc")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_matching_uid_is_the_same_user() {
        assert!(is_same_user(Some(1000), 1000));
        assert!(!is_same_user(Some(1001), 1000));
        assert!(!is_same_user(None, 1000));
    }

    #[cfg(unix)]
    #[test]
    fn a_local_peer_reports_our_own_uid() {
        let (left, _right) = std::os::unix::net::UnixStream::pair().unwrap();
        assert_eq!(peer_uid(&left), Some(current_uid()));
        assert!(peer_is_same_user(&left, current_uid()));
    }
}
