use std::fmt;
use std::io;

#[derive(Debug)]
pub enum PlatformError {
    Unsupported(&'static str),
    Io(io::Error),
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlatformError::Unsupported(what) => write!(f, "platform not supported yet: {what}"),
            PlatformError::Io(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for PlatformError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PlatformError::Io(err) => Some(err),
            PlatformError::Unsupported(_) => None,
        }
    }
}

impl From<io::Error> for PlatformError {
    fn from(err: io::Error) -> PlatformError {
        PlatformError::Io(err)
    }
}

impl From<PlatformError> for io::Error {
    fn from(err: PlatformError) -> io::Error {
        match err {
            PlatformError::Io(err) => err,
            PlatformError::Unsupported(what) => {
                io::Error::new(io::ErrorKind::Unsupported, PlatformError::Unsupported(what))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_renders_a_clear_message() {
        assert_eq!(PlatformError::Unsupported("pty").to_string(), "platform not supported yet: pty");
    }

    #[test]
    fn unsupported_converts_to_an_unsupported_io_error() {
        let err: io::Error = PlatformError::Unsupported("pty").into();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
        assert!(err.to_string().contains("pty"));
    }

    #[test]
    fn io_errors_round_trip_unchanged() {
        let err: io::Error = PlatformError::from(io::Error::from(io::ErrorKind::NotFound)).into();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }
}
