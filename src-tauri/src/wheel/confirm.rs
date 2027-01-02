//! Finish a held gesture without activating the wheel or moving the cursor.
//! Windows invokes both callbacks on the UI thread. Keep them short: record
//! gesture state only, then pass the input on to the foreground application.
use super::{Trigger, HWND, LPARAM, LRESULT, WPARAM};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::VK_ESCAPE, WindowsAndMessaging::*},
};

#[derive(Clone, Copy)]
pub(super) enum End {
    Confirm(HWND),
    Cancel,
}

thread_local! {
    static CHORD: Cell<Option<Trigger>> = const { Cell::new(None) };
    static END: Cell<Option<End>> = const { Cell::new(None) };
    static KEY_UP: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn key_released() -> bool {
    KEY_UP.with(Cell::get)
}

pub(super) fn pending() -> Option<End> {
    END.with(Cell::get)
}

pub(super) fn confirm() {
    if pending().is_none() {
        // A desktop click may activate a different window before the next tick.
        END.with(|end| end.set(Some(End::Confirm(unsafe { GetForegroundWindow() }))));
    }
}

pub(super) fn key(message: u32, vk: u16) {
    match message {
        WM_KEYUP | WM_SYSKEYUP if CHORD.with(|c| c.get().is_some_and(|t| t.released_by(vk))) => {
            KEY_UP.with(|up| up.set(true));
            confirm()
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if vk == VK_ESCAPE => END.with(|e| e.set(Some(End::Cancel))),
        _ => {}
    }
}

pub(super) fn button(message: u32) {
    match message {
        WM_LBUTTONDOWN => confirm(),
        WM_RBUTTONDOWN => END.with(|e| e.set(Some(End::Cancel))),
        _ => {}
    }
}

unsafe extern "system" fn keyboard(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    #[cfg(test)]
    if super::hold_test::scripted() {
        return CallNextHookEx(null_mut(), code, wp, lp);
    }
    if code == HC_ACTION as i32 && lp != 0 {
        key(wp as u32, (*(lp as *const KBDLLHOOKSTRUCT)).vkCode as u16);
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

unsafe extern "system" fn mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    #[cfg(test)]
    if super::hold_test::scripted() {
        return CallNextHookEx(null_mut(), code, wp, lp);
    }
    if code == HC_ACTION as i32 {
        if matches!(wp as u32, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) && lp != 0 {
            super::wheel_message(
                super::ScrollSource::Hook,
                wp as u32,
                (*(lp as *const MSLLHOOKSTRUCT)).mouseData,
            );
        } else {
            button(wp as u32);
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

#[cfg(test)]
pub(super) fn wheel_delta(data: u32) {
    super::wheel_message(super::ScrollSource::Hook, WM_MOUSEWHEEL, data);
}

pub(super) struct Watch {
    keyboard: HHOOK,
    mouse: HHOOK,
}

impl Watch {
    pub(super) fn start(trigger: Trigger) -> Self {
        END.with(|e| e.set(None));
        KEY_UP.with(|up| up.set(false));
        CHORD.with(|c| c.set(Some(trigger)));
        let keyboard = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard),
                GetModuleHandleW(null_mut()),
                0,
            )
        };
        Self {
            keyboard,
            mouse: null_mut(),
        }
    }

    pub(super) fn has_keyboard(&self) -> bool {
        !self.keyboard.is_null()
    }

    pub(super) fn watch_buttons(&mut self) {
        self.mouse =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(null_mut()), 0) };
    }

    pub(super) fn has_buttons(&self) -> bool {
        !self.mouse.is_null()
    }

    pub(super) fn stop_mouse(&mut self) {
        if self.has_buttons() {
            unsafe {
                UnhookWindowsHookEx(self.mouse);
            }
            self.mouse = null_mut();
        }
        END.with(|e| e.set(None));
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for hook in [self.mouse, self.keyboard] {
            if !hook.is_null() {
                unsafe {
                    UnhookWindowsHookEx(hook);
                }
            }
        }
        CHORD.with(|c| c.set(None));
        END.with(|e| e.set(None));
        KEY_UP.with(|up| up.set(false));
    }
}
