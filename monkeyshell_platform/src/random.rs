use std::io;

#[cfg(unix)]
pub fn fill(bytes: &mut [u8]) -> io::Result<()> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")?.read_exact(bytes)
}

#[cfg(windows)]
pub fn fill(bytes: &mut [u8]) -> io::Result<()> {
    getrandom::fill(bytes).map_err(io::Error::other)
}

#[cfg(not(any(unix, windows)))]
pub fn fill(_bytes: &mut [u8]) -> io::Result<()> {
    Err(crate::PlatformError::Unsupported("random bytes").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_overwrites_the_whole_buffer_with_varying_bytes() {
        let mut first = [0u8; 32];
        let mut second = [0u8; 32];
        fill(&mut first).unwrap();
        fill(&mut second).unwrap();
        assert_ne!(first, second);
        assert_ne!(first, [0u8; 32]);
    }
}
