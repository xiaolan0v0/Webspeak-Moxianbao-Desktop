//! Finish a held gesture without activating the wheel or moving the cursor.
//! Windows invokes both callbacks on the UI thread. Keep them short: record
//! gesture state only, then pass the input on to the foreground application.
use super::{Trigger, HWND, LPARAM, LRESULT, POINT, WPARAM};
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
    static TRAIL: Cell<Option<Trail>> = const { Cell::new(None) };
}

// Only used until the first relative packet. A game can move the cursor
// back to its anchor several times between timer ticks. Keep each outward
// step, treating a software warp as a new origin, never as hand motion.
#[derive(Clone, Copy)]
struct Trail {
    last: POINT,
    anchor: Option<POINT>,
    delta: (i32, i32),
    hooked: bool,
}

impl Trail {
    fn new(start: POINT, hidden: bool) -> Self {
        Self {
            last: start,
            anchor: hidden.then_some(start),
            delta: (0, 0),
            hooked: false,
        }
    }

    fn record(&mut self, p: POINT, injected: bool) {
        let old = std::mem::replace(&mut self.last, p);
        if self
            .anchor
            .is_some_and(|a| injected || (a.x == p.x && a.y == p.y))
        {
            return;
        }
        self.delta.0 = self.delta.0.saturating_add(p.x.saturating_sub(old.x));
        self.delta.1 = self.delta.1.saturating_add(p.y.saturating_sub(old.y));
    }
}

fn start_trail() -> Option<Trail> {
    #[cfg(test)]
    if super::hold_test::scripted() {
        return None;
    }
    let mut info = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetCursorInfo(&mut info) } != 0 {
        return Some(Trail::new(
            info.ptScreenPos,
            info.flags & CURSOR_SHOWING == 0,
        ));
    }
    super::cursor().map(|p| Trail::new(p, false))
}

pub(super) fn stop_tracking() {
    TRAIL.with(|t| t.set(None));
}

pub(super) fn take_motion(poll: bool) -> (i32, i32) {
    TRAIL.with(|cell| {
        let Some(mut trail) = cell.get() else {
            return (0, 0);
        };
        if poll && !trail.hooked && pending().is_none() {
            if let Some(p) = super::cursor() {
                trail.record(p, false);
            }
        }
        let delta = std::mem::take(&mut trail.delta);
        cell.set(Some(trail));
        delta
    })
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
        if wp as u32 == WM_MOUSEMOVE && lp != 0 && pending().is_none() {
            TRAIL.with(|cell| {
                // Free desktop pointers keep their existing polling path,
                // including remote desktops that deliver injected motion.
                if let Some(mut trail) = cell.get().filter(|t| t.anchor.is_some()) {
                    let event = &*(lp as *const MSLLHOOKSTRUCT);
                    trail.hooked = true;
                    trail.record(event.pt, event.flags & LLMHF_INJECTED != 0);
                    cell.set(Some(trail));
                }
            });
        } else if matches!(wp as u32, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) && lp != 0 {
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

    pub(super) fn watch_buttons(&mut self, track_cursor: bool) {
        if track_cursor {
            TRAIL.with(|t| t.set(start_trail()));
        }
        self.mouse =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(null_mut()), 0) };
    }

    pub(super) fn has_buttons(&self) -> bool {
        !self.mouse.is_null()
    }

    pub(super) fn stop_mouse(&mut self) {
        stop_tracking();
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
        stop_tracking();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_cursor_warps_preserve_each_outward_step() {
        let anchor = POINT { x: 960, y: 540 };
        let mut trail = Trail::new(anchor, true);
        for _ in 0..8 {
            trail.record(POINT { x: 964, y: 537 }, false);
            trail.record(anchor, false);
        }
        assert_eq!(trail.delta, (32, -24));
        trail.record(POINT { x: 400, y: 300 }, true);
        trail.record(POINT { x: 398, y: 300 }, false);
        assert_eq!(trail.delta, (30, -24));
    }

    #[test]
    fn free_cursor_can_return_to_neutral_and_raw_replaces_the_trail() {
        let center = POINT::default();
        let mut trail = Trail::new(center, false);
        trail.record(POINT { x: 40, y: 0 }, false);
        trail.record(center, false);
        assert_eq!(trail.delta, (0, 0));
        trail.record(POINT { x: 0, y: 50 }, false);
        TRAIL.with(|t| t.set(Some(trail)));
        stop_tracking();
        assert_eq!(take_motion(false), (0, 0));
    }
}
