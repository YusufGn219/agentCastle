use std::fs::File;
use std::time::Duration;

pub const PIPE_PREFIX: &str = r"\\.\pipe\agentcastle-";

pub fn expected_server(pipe: &str) -> Option<u32> {
    pipe.strip_prefix(PIPE_PREFIX)?.split('-').next()?.parse().ok()
}

#[cfg(windows)]
fn served_by(file: &File, pid: u32) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
    let mut server = 0u32;
    unsafe { GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut server) }.is_ok() && server == pid
}

#[cfg(not(windows))]
fn served_by(_file: &File, _pid: u32) -> bool {
    false
}

pub fn open_pipe(pipe: &str) -> Option<File> {
    let pid = expected_server(pipe)?;
    for _ in 0..20 {
        match std::fs::OpenOptions::new().read(true).write(true).open(pipe) {
            Ok(file) => return served_by(&file, pid).then_some(file),
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
    None
}
