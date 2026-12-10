use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

pub const PIPE_PREFIX: &str = r"\\.\pipe\agentcastle-";

pub fn random_suffix() -> String {
    let first = RandomState::new().build_hasher().finish();
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(first);
    format!("{first:016x}{:016x}", hasher.finish())
}

pub fn pipe_name(pid: u32, suffix: &str) -> String {
    format!("{PIPE_PREFIX}{pid}-{suffix}")
}

pub fn server_pid(name: &str) -> Option<u32> {
    name.strip_prefix(PIPE_PREFIX)?.split('-').next()?.parse().ok()
}

#[cfg(windows)]
pub fn owner_only_attributes() -> Result<usize, String> {
    use std::ffi::c_void;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(|e| e.to_string())?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let read = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as *mut c_void), len, &mut len);
        let _ = CloseHandle(token);
        read.map_err(|e| e.to_string())?;
        let user = std::ptr::read_unaligned(buf.as_ptr() as *const TOKEN_USER);

        let mut sid_text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut sid_text).map_err(|e| e.to_string())?;
        let sid = sid_text.to_string().map_err(|e| e.to_string());
        let _ = LocalFree(Some(HLOCAL(sid_text.0 as *mut c_void)));
        let sid = sid?;

        let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})").encode_utf16().chain(Some(0)).collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(sddl.as_ptr()), SDDL_REVISION_1, &mut descriptor, None)
            .map_err(|e| e.to_string())?;
        let attributes = Box::new(SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        });
        Ok(Box::leak(attributes) as *mut SECURITY_ATTRIBUTES as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_random_and_carry_the_server_pid() {
        let a = random_suffix();
        let b = random_suffix();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        let name = pipe_name(4321, &a);
        assert!(name.starts_with(PIPE_PREFIX));
        assert_eq!(server_pid(&name), Some(4321));
        assert_eq!(server_pid(r"\\.\pipe\other-1-2"), None);
        assert_eq!(server_pid(&format!("{PIPE_PREFIX}x-1")), None);
    }

    #[cfg(windows)]
    #[test]
    fn owner_only_attributes_are_built() {
        assert!(owner_only_attributes().unwrap() != 0);
    }
}
