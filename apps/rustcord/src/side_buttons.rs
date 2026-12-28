//! Mouse 4 / Mouse 5 read through raw input. A low-level mouse hook that
//! swallows them (to stop back/forward) hides them from `GetAsyncKeyState`,
//! but raw input still sees the press and the release.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Once;
use windows_sys::Win32::UI::Input::{GetRawInputData, RegisterRawInputDevices, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEMOUSE};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP, RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP, WM_INPUT};

/// Bit 0 = Mouse 4 is held, bit 1 = Mouse 5.
static HELD: AtomicU8 = AtomicU8::new(0);
static LISTENER: Once = Once::new();

/// Whether the side button with virtual-key code `vk` (5 or 6) is held.
/// The first call starts listening.
pub fn held(vk: u32) -> bool {
    LISTENER.call_once(|| {
        let _ = std::thread::Builder::new().name("rustcord-side-buttons".into()).spawn(listen);
    });
    matches!(vk, 5 | 6) && HELD.load(Ordering::Acquire) & (1 << (vk - 5)) != 0
}

/// A hidden message-only window that receives mouse input in the background.
fn listen() {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: A message-only window and its message loop, both on this thread;
    // every pointer is to a live local of the size passed with it.
    unsafe {
        let window = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
        if window.is_null() {
            return;
        }
        // Usage page 1, usage 2: mice.
        let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: window };
        if RegisterRawInputDevices(&device, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            log::warn!("push to talk: couldn't listen for the side buttons");
            return;
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_INPUT {
                let mut input: RAWINPUT = std::mem::zeroed();
                let mut size = std::mem::size_of::<RAWINPUT>() as u32;
                let read = GetRawInputData(msg.lParam as _, RID_INPUT, (&mut input as *mut RAWINPUT).cast(), &mut size, std::mem::size_of::<RAWINPUTHEADER>() as u32);
                if read != u32::MAX && input.header.dwType == RIM_TYPEMOUSE {
                    let flags = u32::from(input.data.mouse.Anonymous.Anonymous.usButtonFlags);
                    for (bit, down, up) in [(1, RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP), (2, RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP)] {
                        if flags & down != 0 {
                            HELD.fetch_or(bit, Ordering::AcqRel);
                        }
                        if flags & up != 0 {
                            HELD.fetch_and(!bit, Ordering::AcqRel);
                        }
                    }
                }
            }
            DispatchMessageW(&msg);
        }
    }
}
