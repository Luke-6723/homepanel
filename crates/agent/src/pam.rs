//! The few libpam calls needed to check a password. Apart from
//! `areas/graphics/nvidia.rs` and one call in `areas/terminal/pty.rs`, this is the only
//! module that uses `unsafe`.
#![allow(unsafe_code)]

use std::{
    ffi::{CStr, CString, c_char, c_int, c_uint, c_void},
    net::IpAddr,
    ptr,
};

use homepanel_protocol::Password;
use nix::libc;
use zeroize::Zeroizing;

use crate::accounts::PasswordCheck;

const SERVICE: &CStr = c"homepanel";

const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_ERROR_MSG: c_int = 3;
const PAM_TEXT_INFO: c_int = 4;
const PAM_RHOST: c_int = 4;
const PAM_FAIL_DELAY: c_int = 10;
const PAM_DISALLOW_NULL_AUTHTOK: c_int = 0x1;

#[repr(C)]
struct PamHandle {
    _private: [u8; 0],
}

#[repr(C)]
struct PamMessage {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct PamResponse {
    text: *mut c_char,
    return_code: c_int,
}

type Converse =
    extern "C" fn(c_int, *const *const PamMessage, *mut *mut PamResponse, *mut c_void) -> c_int;

#[repr(C)]
struct PamConversation {
    converse: Converse,
    data: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conversation: *const PamConversation,
        handle: *mut *mut PamHandle,
    ) -> c_int;
    fn pam_end(handle: *mut PamHandle, status: c_int) -> c_int;
    fn pam_set_item(handle: *mut PamHandle, item: c_int, value: *const c_void) -> c_int;
    fn pam_authenticate(handle: *mut PamHandle, flags: c_int) -> c_int;
    fn pam_acct_mgmt(handle: *mut PamHandle, flags: c_int) -> c_int;
}

struct Transaction {
    handle: *mut PamHandle,
    status: c_int,
}

impl Transaction {
    fn run(&mut self, call: impl FnOnce(*mut PamHandle) -> c_int) -> bool {
        self.status = call(self.handle);
        self.status == PAM_SUCCESS
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        // SAFETY: `handle` came from a successful `pam_start` and is ended once.
        unsafe { pam_end(self.handle, self.status) };
    }
}

pub fn check_password(
    username: &str,
    password: &Password,
    client_address: IpAddr,
) -> PasswordCheck {
    let (Ok(username), Ok(password), Ok(remote_host)) = (
        CString::new(username),
        CString::new(password.expose()).map(Zeroizing::new),
        CString::new(client_address.to_string()),
    ) else {
        return PasswordCheck::WrongPassword;
    };

    let conversation = PamConversation {
        converse: answer_prompts,
        data: password.as_ptr().cast_mut().cast(),
    };
    let mut handle = ptr::null_mut();
    // SAFETY: every pointer refers to a value that outlives the transaction,
    // which is declared after them and so dropped before them.
    let status = unsafe {
        pam_start(
            SERVICE.as_ptr(),
            username.as_ptr(),
            &raw const conversation,
            &raw mut handle,
        )
    };
    if status != PAM_SUCCESS || handle.is_null() {
        tracing::error!("pam_start failed with code {status}");
        return PasswordCheck::AccountUnavailable;
    }
    let mut transaction = Transaction { handle, status };

    // SAFETY: the handle is live; libpam copies the host and keeps the function pointer.
    let is_prepared = transaction
        .run(|handle| unsafe { pam_set_item(handle, PAM_RHOST, remote_host.as_ptr().cast()) })
        && transaction.run(|handle| unsafe {
            pam_set_item(handle, PAM_FAIL_DELAY, skip_delay as *const c_void)
        });
    if !is_prepared {
        tracing::error!("pam_set_item failed with code {}", transaction.status);
        return PasswordCheck::AccountUnavailable;
    }

    // SAFETY: the handle is live.
    if !transaction.run(|handle| unsafe { pam_authenticate(handle, PAM_DISALLOW_NULL_AUTHTOK) }) {
        return PasswordCheck::WrongPassword;
    }
    // SAFETY: the handle is live.
    if !transaction.run(|handle| unsafe { pam_acct_mgmt(handle, PAM_DISALLOW_NULL_AUTHTOK) }) {
        return PasswordCheck::AccountUnavailable;
    }

    PasswordCheck::Accepted
}

/// The service gives every failed sign-in the same duration, so PAM must not add
/// a delay that would tell a wrong password from a refused account.
extern "C" fn skip_delay(_status: c_int, _microseconds: c_uint, _data: *mut c_void) {}

/// Answers hidden prompts with the password. libpam frees the replies, so they
/// must come from the C allocator.
extern "C" fn answer_prompts(
    count: c_int,
    messages: *const *const PamMessage,
    responses: *mut *mut PamResponse,
    data: *mut c_void,
) -> c_int {
    let Ok(count) = usize::try_from(count) else {
        return PAM_CONV_ERR;
    };
    if count == 0 || messages.is_null() || responses.is_null() || data.is_null() {
        return PAM_CONV_ERR;
    }

    // SAFETY: `calloc` returns zeroed memory for `count` replies or null.
    let replies: *mut PamResponse = unsafe { libc::calloc(count, size_of::<PamResponse>()) }.cast();
    if replies.is_null() {
        return PAM_BUF_ERR;
    }

    for index in 0..count {
        // SAFETY: libpam passes `count` valid message pointers, and `replies`
        // has room for `count` items.
        let status = unsafe {
            answer_prompt(
                &**messages.add(index),
                &mut *replies.add(index),
                data.cast(),
            )
        };
        if status != PAM_SUCCESS {
            // SAFETY: the first `count` replies are initialised and owned here.
            unsafe { free_replies(replies, count) };
            return status;
        }
    }

    // SAFETY: checked for null above.
    unsafe { *responses = replies };
    PAM_SUCCESS
}

/// # Safety
/// `password` must point to a string ending in a null byte.
unsafe fn answer_prompt(
    message: &PamMessage,
    reply: &mut PamResponse,
    password: *const c_char,
) -> c_int {
    match message.style {
        PAM_PROMPT_ECHO_OFF => {
            // SAFETY: guaranteed by the caller.
            reply.text = unsafe { libc::strdup(password) };
            if reply.text.is_null() {
                return PAM_BUF_ERR;
            }
            PAM_SUCCESS
        }
        PAM_ERROR_MSG | PAM_TEXT_INFO => PAM_SUCCESS,
        _ => PAM_CONV_ERR,
    }
}

/// # Safety
/// `replies` must be a C allocation of `count` replies whose texts are null or
/// C strings from the C allocator.
unsafe fn free_replies(replies: *mut PamResponse, count: usize) {
    for index in 0..count {
        // SAFETY: guaranteed by the caller.
        unsafe {
            let text = (*replies.add(index)).text;
            if !text.is_null() {
                libc::explicit_bzero(text.cast(), libc::strlen(text));
                libc::free(text.cast());
            }
        }
    }
    // SAFETY: guaranteed by the caller.
    unsafe { libc::free(replies.cast()) };
}
