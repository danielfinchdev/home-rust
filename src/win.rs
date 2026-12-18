//! The few Windows calls the app needs, behind safe functions.

use std::{ffi::c_void, path::Path, ptr, sync::OnceLock};

use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LocalFree},
    Globalization::GetUserDefaultUILanguage,
    Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom, CRYPT_INTEGER_BLOB,
        CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
    System::{
        Power::{DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification},
        Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
            RegGetValueW, RegSetKeyValueW,
        },
        Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
    },
    UI::{
        Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW},
        WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, DEVICE_NOTIFY_CALLBACK, GetForegroundWindow,
            MB_ICONERROR, MB_OK, MessageBoxW, PBT_APMRESUMEAUTOMATIC, SW_SHOWNORMAL,
        },
    },
};

pub const APP_ID: &str = "danielfinchdev.home-rust";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager records that the user turned an entry off.
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const RUN_VALUE: &str = "home-rust";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Holds the single-instance event. A second launch signals it and exits.
pub struct Instance(HANDLE);

impl Instance {
    pub fn acquire(key: &str) -> Option<Self> {
        let name = wide(&format!("Local\\home-rust-{key}"));
        unsafe {
            let event = CreateEventW(ptr::null(), 0, 0, name.as_ptr());
            if !event.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(event);
                CloseHandle(event);
                return None;
            }
            Some(Self(event))
        }
    }

    /// Calls `callback` every time the user launches the app again.
    pub fn on_relaunch(self, callback: impl Fn() + Send + 'static) {
        if self.0.is_null() {
            return;
        }
        let handle = self.0 as usize;
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(handle as HANDLE, INFINITE) } == 0 {
                callback();
            }
        });
    }
}

fn crypt(data: &[u8], seal: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into().ok()?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    let (none, unused) = (ptr::null(), ptr::null_mut());
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &input,
                none,
                ptr::null(),
                unused,
                ptr::null(),
                flags,
                &mut output,
            )
        } else {
            let description = ptr::null_mut();
            CryptUnprotectData(
                &input,
                description,
                ptr::null(),
                unused,
                ptr::null(),
                flags,
                &mut output,
            )
        };
        if ok == 0 {
            return None;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Some(bytes)
    }
}

/// Encrypts for the current Windows user (DPAPI).
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    crypt(data, true)
}

pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    crypt(data, false)
}

pub fn random_hex() -> String {
    let mut bytes = [0u8; 16];
    let status = unsafe {
        BCryptGenRandom(
            ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    assert_eq!(status, 0, "system random generator failed");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn registry_get(key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (status == 0).then(|| {
        let length = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..length])
    })
}

fn registry_set(key: &str, name: &str, value: &str) -> bool {
    let value = wide(value);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        ) == 0
    }
}

fn autostart_vetoed() -> bool {
    let mut data = [0u8; 12];
    let mut size = data.len() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(APPROVED_KEY).as_ptr(),
            wide(RUN_VALUE).as_ptr(),
            RRF_RT_REG_BINARY,
            ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    status == 0 && data[0] & 1 == 1
}

fn registry_delete(key: &str, name: &str) {
    unsafe {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr());
    }
}

pub fn autostart_enabled() -> bool {
    registry_get(RUN_KEY, RUN_VALUE).is_some() && !autostart_vetoed()
}

pub fn set_autostart(enabled: bool) -> bool {
    registry_delete(APPROVED_KEY, RUN_VALUE);
    if enabled {
        return std::env::current_exe().is_ok_and(|exe| {
            let command = format!("\"{}\" --hidden", exe.display());
            registry_set(RUN_KEY, RUN_VALUE, &command)
        });
    }
    registry_delete(RUN_KEY, RUN_VALUE);
    !autostart_enabled()
}

/// Gives toasts the app's own name and icon without needing an installer.
pub fn register_app_id(icon: &Path) {
    let key = format!(r"Software\Classes\AppUserModelId\{APP_ID}");
    registry_set(&key, "DisplayName", "home-rust");
    registry_set(&key, "IconUri", &icon.to_string_lossy());
    unsafe { SetCurrentProcessExplicitAppUserModelID(wide(APP_ID).as_ptr()) };
}

pub fn system_language() -> &'static str {
    const SPANISH: u16 = 0x0a;
    match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        SPANISH => "es",
        _ => "en",
    }
}

/// Opens a web link in the default browser. Other schemes are ignored on
/// purpose: a page must not be able to launch local programs.
pub fn open_in_browser(url: &str) {
    let Ok(url) = url::Url::parse(url) else {
        return;
    };
    if matches!(url.scheme(), "http" | "https") {
        unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                wide("open").as_ptr(),
                wide(url.as_str()).as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

pub fn error_box(text: &str) {
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            wide(text).as_ptr(),
            wide("home-rust").as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

static ON_RESUME: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Calls `callback` when the PC wakes from sleep.
pub fn on_resume(callback: impl Fn() + Send + Sync + 'static) {
    unsafe extern "system" fn notify(_: *const c_void, kind: u32, _: *const c_void) -> u32 {
        if kind == PBT_APMRESUMEAUTOMATIC
            && let Some(callback) = ON_RESUME.get()
        {
            callback();
        }
        0
    }
    if ON_RESUME.set(Box::new(callback)).is_err() {
        return;
    }
    // Windows keeps the pointer for as long as the process lives.
    let parameters = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(notify),
        Context: ptr::null_mut(),
    }));
    let mut registration = ptr::null_mut();
    unsafe {
        PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            ptr::from_mut(parameters).cast(),
            &mut registration,
        );
    }
}

/// True if the window, or the web page inside it, has the keyboard.
pub fn is_foreground(window: isize) -> bool {
    unsafe { GetForegroundWindow() as isize == window }
}

pub fn device_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into())
}
