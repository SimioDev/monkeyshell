#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::io::{self, Read, Write};
    use std::mem;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{
        ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY,
        ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE, LocalFree, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
        ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
    };
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
        PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
        WaitNamedPipeW,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, GetCurrentProcess, INFINITE, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
        WaitForSingleObject,
    };

    const BUFFER_BYTES: u32 = 64 * 1024;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn raw(handle: &OwnedHandle) -> HANDLE {
        handle.as_raw_handle() as HANDLE
    }

    fn os_error(code: u32) -> io::Error {
        io::Error::from_raw_os_error(code as i32)
    }

    fn process_user_sid(process: HANDLE) -> io::Result<String> {
        let mut token: HANDLE = ptr::null_mut();
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut needed = 0u32;
        unsafe { GetTokenInformation(raw(&token), TokenUser, ptr::null_mut(), 0, &mut needed) };
        if needed == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
        let read = unsafe {
            GetTokenInformation(raw(&token), TokenUser, buffer.as_mut_ptr().cast::<c_void>(), needed, &mut needed)
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        let user = unsafe { &*(buffer.as_ptr().cast::<TOKEN_USER>()) };
        let mut text: *mut u16 = ptr::null_mut();
        if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut length = 0;
        while unsafe { *text.add(length) } != 0 {
            length += 1;
        }
        let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
        unsafe { LocalFree(text.cast::<c_void>()) };
        Ok(sid)
    }

    pub fn current_user_sid() -> io::Result<String> {
        process_user_sid(unsafe { GetCurrentProcess() })
    }

    fn pid_belongs_to_current_user(pid: u32) -> bool {
        let Ok(ours) = current_user_sid() else {
            return false;
        };
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return false;
        }
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        process_user_sid(raw(&process)).is_ok_and(|theirs| theirs == ours)
    }

    pub fn pipe_name(namespace: &str, key: &str) -> io::Result<String> {
        let sid = current_user_sid()?;
        Ok(format!(
            "\\\\.\\pipe\\{namespace}-{:016x}-{:016x}",
            crate::fs::fnv1a(sid.as_bytes()),
            crate::fs::fnv1a(key.as_bytes())
        ))
    }

    struct Security {
        descriptor: *mut c_void,
    }

    unsafe impl Send for Security {}

    impl Security {
        fn current_user_only() -> io::Result<Security> {
            let sddl = wide(&format!("D:P(A;;GA;;;{})", current_user_sid()?));
            let mut descriptor: *mut c_void = ptr::null_mut();
            let converted = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor,
                    ptr::null_mut(),
                )
            };
            if converted == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Security { descriptor })
        }

        fn attributes(&self) -> SECURITY_ATTRIBUTES {
            SECURITY_ATTRIBUTES {
                nLength: mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: self.descriptor,
                bInheritHandle: 0,
            }
        }
    }

    impl Drop for Security {
        fn drop(&mut self) {
            unsafe {
                LocalFree(self.descriptor);
            }
        }
    }

    fn run_overlapped(
        handle: HANDLE,
        timeout: Option<Duration>,
        start: impl FnOnce(*mut OVERLAPPED) -> i32,
    ) -> io::Result<usize> {
        let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        let mut overlapped: OVERLAPPED = unsafe { mem::zeroed() };
        overlapped.hEvent = raw(&event);
        if start(&mut overlapped) == 0 {
            let code = unsafe { GetLastError() };
            if code != ERROR_IO_PENDING {
                return Err(os_error(code));
            }
            let wait = timeout.map_or(INFINITE, |limit| limit.as_millis().min(u128::from(INFINITE - 1)) as u32);
            if unsafe { WaitForSingleObject(raw(&event), wait) } == WAIT_TIMEOUT {
                unsafe { CancelIoEx(handle, &overlapped) };
                let mut done = 0u32;
                if unsafe { GetOverlappedResult(handle, &overlapped, &mut done, 1) } == 0 {
                    let code = unsafe { GetLastError() };
                    return Err(if code == ERROR_OPERATION_ABORTED {
                        io::Error::from(io::ErrorKind::TimedOut)
                    } else {
                        os_error(code)
                    });
                }
                return Ok(done as usize);
            }
        }
        let mut done = 0u32;
        if unsafe { GetOverlappedResult(handle, &overlapped, &mut done, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(done as usize)
    }

    pub struct PipeStream {
        handle: OwnedHandle,
        read_timeout: Option<Duration>,
        write_timeout: Option<Duration>,
    }

    impl PipeStream {
        fn new(handle: OwnedHandle) -> PipeStream {
            PipeStream { handle, read_timeout: None, write_timeout: None }
        }

        pub fn connect(name: &str, timeout: Duration) -> io::Result<PipeStream> {
            let wide_name = wide(name);
            let deadline = Instant::now() + timeout;
            loop {
                let handle = unsafe {
                    CreateFileW(
                        wide_name.as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        0,
                        ptr::null(),
                        OPEN_EXISTING,
                        FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                        ptr::null_mut(),
                    )
                };
                if handle != INVALID_HANDLE_VALUE {
                    return Ok(PipeStream::new(unsafe { OwnedHandle::from_raw_handle(handle) }));
                }
                let code = unsafe { GetLastError() };
                let now = Instant::now();
                if code != ERROR_PIPE_BUSY {
                    return Err(os_error(code));
                }
                if now >= deadline {
                    return Err(io::Error::from(io::ErrorKind::TimedOut));
                }
                let slice = (deadline - now).min(Duration::from_millis(50));
                unsafe { WaitNamedPipeW(wide_name.as_ptr(), slice.as_millis().max(1) as u32) };
            }
        }

        pub fn set_read_timeout(&mut self, timeout: Option<Duration>) {
            self.read_timeout = timeout;
        }

        pub fn set_write_timeout(&mut self, timeout: Option<Duration>) {
            self.write_timeout = timeout;
        }

        pub fn try_clone(&self) -> io::Result<PipeStream> {
            Ok(PipeStream {
                handle: self.handle.try_clone()?,
                read_timeout: self.read_timeout,
                write_timeout: self.write_timeout,
            })
        }

        pub fn client_is_current_user(&self) -> bool {
            let mut pid = 0u32;
            unsafe { GetNamedPipeClientProcessId(raw(&self.handle), &mut pid) != 0 && pid_belongs_to_current_user(pid) }
        }

        pub fn server_is_current_user(&self) -> bool {
            let mut pid = 0u32;
            unsafe { GetNamedPipeServerProcessId(raw(&self.handle), &mut pid) != 0 && pid_belongs_to_current_user(pid) }
        }
    }

    impl Read for PipeStream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            let handle = raw(&self.handle);
            let length = buf.len().min(u32::MAX as usize) as u32;
            let pointer = buf.as_mut_ptr();
            let result = run_overlapped(handle, self.read_timeout, |overlapped| unsafe {
                ReadFile(handle, pointer.cast(), length, ptr::null_mut(), overlapped)
            });
            match result {
                Err(error)
                    if matches!(
                        error.raw_os_error().map(|code| code as u32),
                        Some(ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED)
                    ) =>
                {
                    Ok(0)
                }
                other => other,
            }
        }
    }

    impl Write for PipeStream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            let handle = raw(&self.handle);
            let length = buf.len().min(u32::MAX as usize) as u32;
            let pointer = buf.as_ptr();
            let result = run_overlapped(handle, self.write_timeout, |overlapped| unsafe {
                WriteFile(handle, pointer.cast(), length, ptr::null_mut(), overlapped)
            });
            match result {
                Err(error) if error.raw_os_error().map(|code| code as u32) == Some(ERROR_NO_DATA) => {
                    Err(io::Error::from(io::ErrorKind::BrokenPipe))
                }
                other => other,
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn create_instance(name: &[u16], security: &Security, first: bool) -> io::Result<OwnedHandle> {
        let mut open_mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
        if first {
            open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        let attributes = security.attributes();
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER_BYTES,
                BUFFER_BYTES,
                0,
                &attributes,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    pub struct PipeListener {
        name: Vec<u16>,
        security: Security,
        pending: OwnedHandle,
    }

    impl PipeListener {
        pub fn bind(name: &str) -> io::Result<PipeListener> {
            let security = Security::current_user_only()?;
            let name = wide(name);
            let pending = create_instance(&name, &security, true)?;
            Ok(PipeListener { name, security, pending })
        }

        pub fn accept(&mut self) -> io::Result<PipeStream> {
            let replacement = create_instance(&self.name, &self.security, false)?;
            let current = mem::replace(&mut self.pending, replacement);
            let handle = raw(&current);
            match run_overlapped(handle, None, |overlapped| unsafe { ConnectNamedPipe(handle, overlapped) }) {
                Ok(_) => {}
                Err(error) if error.raw_os_error().map(|code| code as u32) == Some(ERROR_PIPE_CONNECTED) => {}
                Err(error) => return Err(error),
            }
            Ok(PipeStream::new(current))
        }
    }
}

#[cfg(windows)]
pub use imp::{PipeListener, PipeStream, current_user_sid, pipe_name};

#[cfg(not(windows))]
mod imp {
    use std::io::{self, Read, Write};
    use std::time::Duration;

    use crate::PlatformError;

    fn unsupported() -> io::Error {
        PlatformError::Unsupported("named pipes").into()
    }

    pub fn current_user_sid() -> io::Result<String> {
        Err(unsupported())
    }

    pub fn pipe_name(_namespace: &str, _key: &str) -> io::Result<String> {
        Err(unsupported())
    }

    pub struct PipeStream;

    impl PipeStream {
        pub fn connect(_name: &str, _timeout: Duration) -> io::Result<PipeStream> {
            Err(unsupported())
        }

        pub fn set_read_timeout(&mut self, _timeout: Option<Duration>) {}

        pub fn set_write_timeout(&mut self, _timeout: Option<Duration>) {}

        pub fn try_clone(&self) -> io::Result<PipeStream> {
            Err(unsupported())
        }

        pub fn client_is_current_user(&self) -> bool {
            false
        }

        pub fn server_is_current_user(&self) -> bool {
            false
        }
    }

    impl Read for PipeStream {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            Err(unsupported())
        }
    }

    impl Write for PipeStream {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(unsupported())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(unsupported())
        }
    }

    pub struct PipeListener;

    impl PipeListener {
        pub fn bind(_name: &str) -> io::Result<PipeListener> {
            Err(unsupported())
        }

        pub fn accept(&mut self) -> io::Result<PipeStream> {
            Err(unsupported())
        }
    }
}

#[cfg(not(windows))]
pub use imp::{PipeListener, PipeStream, current_user_sid, pipe_name};

#[cfg(all(test, not(windows)))]
mod unsupported_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn named_pipes_report_unsupported_outside_windows() {
        assert!(PipeListener::bind("x").is_err());
        assert!(PipeStream::connect("x", Duration::from_millis(1)).is_err());
        assert!(pipe_name("a", "b").is_err());
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::{self, Read, Write};
    use std::time::Duration;

    fn unique(label: &str) -> String {
        pipe_name("monkeyshell-test", &format!("{label}-{}-{:?}", std::process::id(), std::time::Instant::now()))
            .unwrap()
    }

    #[test]
    fn data_round_trips_between_a_listener_and_a_client() {
        let name = unique("roundtrip");
        let mut listener = PipeListener::bind(&name).unwrap();
        let server = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap();
            assert!(stream.client_is_current_user());
            let mut buf = [0u8; 5];
            stream.read_exact(&mut buf).unwrap();
            stream.write_all(&buf.map(|b| b.to_ascii_uppercase())).unwrap();
            let mut rest = Vec::new();
            stream.read_to_end(&mut rest).unwrap();
            rest
        });
        let mut client = PipeStream::connect(&name, Duration::from_secs(5)).unwrap();
        assert!(client.server_is_current_user());
        client.write_all(b"hello").unwrap();
        let mut reply = [0u8; 5];
        client.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"HELLO");
        drop(client);
        assert!(server.join().unwrap().is_empty());
    }

    #[test]
    fn a_second_listener_with_the_same_name_is_refused() {
        let name = unique("exclusive");
        let _first = PipeListener::bind(&name).unwrap();
        assert!(PipeListener::bind(&name).is_err());
    }

    #[test]
    fn connecting_to_a_missing_pipe_is_not_found() {
        let error = PipeStream::connect(&unique("missing"), Duration::from_millis(100)).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_silent_peer_makes_a_read_time_out_instead_of_hanging() {
        let name = unique("timeout");
        let mut listener = PipeListener::bind(&name).unwrap();
        let server = std::thread::spawn(move || {
            let stream = listener.accept().unwrap();
            std::thread::sleep(Duration::from_millis(600));
            drop(stream);
        });
        let mut client = PipeStream::connect(&name, Duration::from_secs(5)).unwrap();
        client.set_read_timeout(Some(Duration::from_millis(150)));
        let started = std::time::Instant::now();
        let error = client.read(&mut [0u8; 4]).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_millis(550));
        server.join().unwrap();
    }

    #[test]
    fn many_clients_in_a_row_are_all_accepted() {
        let name = unique("many");
        let mut listener = PipeListener::bind(&name).unwrap();
        let server = std::thread::spawn(move || {
            for _ in 0..5 {
                let mut stream = listener.accept().unwrap();
                let mut buf = [0u8; 1];
                stream.read_exact(&mut buf).unwrap();
                stream.write_all(&buf).unwrap();
            }
        });
        for byte in 0..5u8 {
            let mut client = PipeStream::connect(&name, Duration::from_secs(5)).unwrap();
            client.write_all(&[byte]).unwrap();
            let mut back = [0u8; 1];
            client.read_exact(&mut back).unwrap();
            assert_eq!(back[0], byte);
        }
        server.join().unwrap();
    }

    #[test]
    fn the_pipe_name_is_stable_per_key_and_distinct_across_keys() {
        assert_eq!(pipe_name("ns", "a").unwrap(), pipe_name("ns", "a").unwrap());
        assert_ne!(pipe_name("ns", "a").unwrap(), pipe_name("ns", "b").unwrap());
        assert!(pipe_name("ns", "a").unwrap().starts_with("\\\\.\\pipe\\ns-"));
    }
}
