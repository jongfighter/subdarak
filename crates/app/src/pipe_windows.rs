//! 시스템, 관리자, 지금 사용자가 쓸 수 있는 파이프를 만든다.
// 부팅 때 켜진 본체는 관리자 권한이고 화면은 아니어서, 기본 권한으로는 화면이 쓰지 못한다.
use std::io;
use std::path::Path;
use std::ptr::null_mut;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// 파이프에 줄 권한(SDDL, 널로 끝나는 UTF-16).
pub fn rights() -> io::Result<Vec<u16>> {
    let sddl = format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{})", user()?);
    Ok(sddl.encode_utf16().chain([0]).collect())
}

pub fn create(options: &ServerOptions, path: &Path, rights: &[u16]) -> io::Result<NamedPipeServer> {
    let mut descriptor = null_mut();
    check(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rights.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    })?;
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let pipe =
        unsafe { options.create_with_security_attributes_raw(path, (&raw mut attributes).cast()) };
    unsafe { LocalFree(descriptor) };
    pipe
}

// 이 프로세스를 돌리는 사용자의 SID.
fn user() -> io::Result<String> {
    let mut token = null_mut();
    check(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) })?;
    // TOKEN_USER 뒤에 SID가 붙는다. 가장 긴 SID도 들어간다.
    let mut buffer = [0u64; 16];
    let mut length = 0;
    let read = check(unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut length,
        )
    });
    unsafe { CloseHandle(token) };
    read?;
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut text = null_mut();
    check(unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) })?;
    let length = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
    let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
    unsafe { LocalFree(text.cast()) };
    Ok(sid)
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
