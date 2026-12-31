//! Selection shortcuts and mouse input belong to the visible wheel only.
use std::{
    cell::RefCell,
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::{
            KeyboardAndMouse::{
                GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_CONTROL,
                VK_ESCAPE, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMPAD0, VK_NUMPAD1, VK_NUMPAD2,
                VK_NUMPAD3, VK_NUMPAD4, VK_NUMPAD5, VK_NUMPAD6, VK_NUMPAD7, VK_NUMPAD8, VK_PRIOR,
                VK_RWIN, VK_SHIFT,
            },
            *,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const ID: usize = 0x5300;
// Registration IDs are physical keys. The shell uses the same slot numbers
// for both rows, with 9..=13 reserved for cancel, paging and scrolling.
const NUMPAD: usize = 12;
const KEYS: [u16; NUMPAD + 9] = [
    48, 49, 50, 51, 52, 53, 54, 55, 56, VK_ESCAPE, VK_PRIOR, VK_NEXT, VK_NUMPAD0, VK_NUMPAD1,
    VK_NUMPAD2, VK_NUMPAD3, VK_NUMPAD4, VK_NUMPAD5, VK_NUMPAD6, VK_NUMPAD7, VK_NUMPAD8,
];
const DIGITS: u32 = 0x1ff | (0x1ff << NUMPAD);

fn action(index: usize) -> i32 {
    if index >= NUMPAD {
        (index - NUMPAD) as i32
    } else {
        index as i32
    }
}

fn available(registered: u32) -> u32 {
    (registered & ((1 << NUMPAD) - 1)) | (registered >> NUMPAD)
}

fn down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn digits(registered: u32) -> u32 {
    let mut mask = registered & DIGITS;
    let mut pressed = 0;
    while mask != 0 {
        let index = mask.trailing_zeros() as usize;
        if down(KEYS[index]) {
            pressed |= 1 << index;
        }
        mask &= mask - 1;
    }
    pressed
}

#[derive(Default)]
struct SelectionKeys {
    held: u32,
}

impl SelectionKeys {
    // A held opener (e.g. the 1 in Alt+1) must be released before selection.
    // Remember modified presses too, even if the modifier comes up first.
    fn sample(&mut self, pressed: u32, modified: bool) -> Option<i32> {
        let new = pressed & !self.held;
        self.held = pressed;
        (!modified && new != 0).then(|| action(new.trailing_zeros() as usize))
    }

    fn hotkey(&mut self, index: usize) -> Option<i32> {
        let bit = 1 << index;
        if bit & DIGITS == 0 {
            return Some(action(index));
        }
        self.sample(self.held | bit, false)
    }
}
const TTL: Duration = Duration::from_secs(15);
// The shell assigns low IDs to previews. Native background sessions use
// the upper half so delayed WebView callbacks cannot close a newer wheel.
const BACKGROUND: u32 = 1 << 31;
static NEXT: AtomicU32 = AtomicU32::new(0);
struct Active {
    app: AppHandle,
    session: u32,
    foreground: HWND,
    previous: Option<RAWINPUTDEVICE>,
    registered: u32,
    selection: SelectionKeys,
    deadline: Instant,
    delta: i32,
}
thread_local! {static ACTIVE:RefCell<Option<Active>>=const{RefCell::new(None)};}
fn emit(state: &Active, code: i32) {
    let _ = state
        .app
        .emit_to("main", "wheel-control", (state.session, code));
    if code == 9 {
        let _ = state.app.emit_to("wheel", "wheel-closed", state.session);
    }
}

// Called on the native UI thread, which also owns ACTIVE and the wheel HWND.
pub fn background_toggle(app: &AppHandle) -> tauri::Result<bool> {
    let Some(w) = app.get_webview_window("wheel") else {
        return Ok(false);
    };
    let hwnd = w.hwnd()?.0 as HWND;
    if ACTIVE.with(|slot| slot.borrow().is_some()) {
        unsafe {
            stop(hwnd, true);
        }
        return Ok(true);
    }
    if let Some(main) = app.get_webview_window(super::MAIN) {
        if unsafe { GetForegroundWindow() } == main.hwnd()?.0 as HWND {
            return Ok(false);
        }
    }
    let session = BACKGROUND | NEXT.fetch_add(1, Ordering::Relaxed);
    super::desktop::show_wheel(app, session)?;
    Ok(true)
}

// Preserve any raw mouse registration already made by the host runtime.
// Never request keyboard input, suppress legacy input or change cursor capture.
unsafe fn mouse(hwnd: HWND) -> Option<RAWINPUTDEVICE> {
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    let mut devices = [RAWINPUTDEVICE::default(); 64];
    let mut count = devices.len() as u32;
    let n = GetRegisteredRawInputDevices(devices.as_mut_ptr(), &mut count, size) as usize;
    let old = devices
        .get(..n)?
        .iter()
        .find(|d| d.usUsagePage == 1 && d.usUsage == 2)
        .copied()
        .unwrap_or(RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: null_mut(),
        });
    let request = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    (RegisterRawInputDevices(&request, 1, size) != 0).then_some(old)
}

unsafe fn stop(hwnd: HWND, notify: bool) {
    let Some(state) = ACTIVE.with(|slot| slot.take()) else {
        return;
    };
    KillTimer(hwnd, ID);
    for i in 0..KEYS.len() {
        if state.registered & (1 << i) != 0 {
            UnregisterHotKey(hwnd, (ID + i) as i32);
        }
    }
    if let Some(previous) = state.previous {
        RegisterRawInputDevices(&previous, 1, size_of::<RAWINPUTDEVICE>() as u32);
    }
    RemoveWindowSubclass(hwnd, Some(messages), ID);
    if notify {
        ShowWindow(hwnd, SW_HIDE);
        emit(&state, 9);
    }
}

fn steps(remainder: &mut i32, delta: i16) -> i32 {
    *remainder += i32::from(delta);
    let ticks = *remainder / 120;
    *remainder %= 120;
    ticks
}
unsafe extern "system" fn messages(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_TIMER if wp == ID => {
            let expired = ACTIVE.with(|s| {
                s.borrow_mut().as_mut().is_some_and(|st| {
                    let fg = GetForegroundWindow();
                    // Windows briefly reports a null HWND during an Alt+Tab.
                    if st.foreground.is_null() && fg != hwnd {
                        st.foreground = fg;
                    }
                    if Instant::now() >= st.deadline
                        || IsWindowVisible(hwnd) == 0
                        || (!fg.is_null() && fg != st.foreground && fg != hwnd)
                    {
                        return true;
                    }
                    // Keep WM_HOTKEY for short taps. Some foreground apps swallow
                    // the notification, so also check digit edges while visible.
                    let pressed = digits(st.registered);
                    let modified = fg.is_null()
                        || (pressed != 0
                            && [VK_MENU, VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN]
                                .into_iter()
                                .any(down));
                    if let Some(code) = st.selection.sample(pressed, modified) {
                        emit(st, code);
                    }
                    false
                })
            });
            if expired {
                stop(hwnd, true)
            }
            return 0;
        }
        WM_HOTKEY if (ID..ID + KEYS.len()).contains(&wp) => {
            if wp == ID + 9 {
                stop(hwnd, true);
                return 0;
            }
            ACTIVE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    let index = wp - ID;
                    if st.registered & (1 << index) != 0 {
                        if let Some(code) = st.selection.hotkey(index) {
                            emit(st, code);
                        }
                    }
                }
            });
            return 0;
        }
        WM_INPUT => {
            let mut raw = RAWINPUT::default();
            let mut len = size_of::<RAWINPUT>() as u32;
            let n = GetRawInputData(
                lp as _,
                RID_INPUT,
                (&mut raw as *mut RAWINPUT).cast(),
                &mut len,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if n != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE {
                let button = raw.data.mouse.Anonymous.Anonymous;
                if u32::from(button.usButtonFlags) & RI_MOUSE_WHEEL != 0 {
                    ACTIVE.with(|s| {
                        if let Some(st) = s.borrow_mut().as_mut() {
                            let ticks = steps(&mut st.delta, button.usButtonData as i16);
                            if ticks != 0 {
                                emit(st, if ticks > 0 { 12 } else { 13 });
                            }
                        }
                    });
                }
            }
        }
        WM_NCDESTROY => stop(hwnd, false),
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

pub fn dismiss(w: &WebviewWindow, session: Option<u32>) -> tauri::Result<()> {
    let handle = w.hwnd()?.0 as usize;
    w.run_on_main_thread(move || unsafe {
        if ACTIVE.with(|slot| {
            slot.borrow()
                .as_ref()
                .is_some_and(|st| Some(st.session) == session)
        }) {
            stop(handle as HWND, true);
        }
    })
}

pub fn attach(w: &WebviewWindow, session: u32) -> tauri::Result<()> {
    let handle = w.hwnd()?.0 as usize;
    let app = w.app_handle().clone();
    w.run_on_main_thread(move || unsafe {
        let hwnd = handle as HWND;
        stop(hwnd, false);
        if SetWindowSubclass(hwnd, Some(messages), ID, 0) == 0 {
            let _ = app.emit_to("main", "wheel-control", (session, 9));
            return;
        }
        let mut state = Active {
            app,
            session,
            foreground: GetForegroundWindow(),
            previous: mouse(hwnd),
            registered: 0,
            selection: SelectionKeys::default(),
            deadline: Instant::now() + TTL,
            delta: 0,
        };
        for (i, key) in KEYS.iter().enumerate() {
            if RegisterHotKey(hwnd, (ID + i) as i32, MOD_NOREPEAT, u32::from(*key)) != 0 {
                state.registered |= 1 << i;
            }
        }
        state.selection.held = digits(state.registered);
        let inputs = (
            session,
            available(state.registered),
            state.previous.is_some(),
        );
        let app = state.app.clone();
        ACTIVE.with(|slot| slot.replace(Some(state)));
        if SetTimer(hwnd, ID, 16, None) == 0 {
            stop(hwnd, true);
            return;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        if SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        ) == 0
        {
            stop(hwnd, true);
            return;
        }
        if session & BACKGROUND != 0 {
            let _ = app.emit_to("wheel", "wheel-show", inputs);
        }
        let _ = app.emit_to("main", "wheel-inputs", inputs);
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_keyboards_select_the_same_slots() {
        for i in 0..=8 {
            assert_eq!(KEYS[i], 0x30 + i as u16);
            assert_eq!(KEYS[NUMPAD + i], VK_NUMPAD0 + i as u16);
            for index in [i, NUMPAD + i] {
                let mut keys = SelectionKeys::default();
                assert_eq!(available(1 << index), 1 << i);
                assert_eq!(keys.hotkey(index), Some(i as i32));
                assert_eq!(keys.sample(1 << index, false), None);
                assert_eq!(keys.sample(0, false), None);
                assert_eq!(keys.sample(1 << index, false), Some(i as i32));
                assert_eq!(keys.hotkey(index), None);
            }
        }
        for i in 9..=11 {
            assert_eq!(SelectionKeys::default().hotkey(i), Some(i as i32));
        }
    }

    #[test]
    fn alt_one_requires_a_fresh_press_and_ignores_repeats() {
        let one = 1 << 1;
        let mut keys = SelectionKeys { held: one };
        assert_eq!(keys.hotkey(1), None);
        assert_eq!(keys.sample(one, false), None);
        assert_eq!(keys.sample(0, false), None);
        assert_eq!(keys.sample(one, true), None);
        assert_eq!(keys.sample(one, false), None);
        assert_eq!(keys.sample(0, false), None);
        assert_eq!(keys.sample(one, false), Some(1));
        assert_eq!(keys.sample(one, false), None);
        assert_eq!(keys.hotkey(1), None);
    }

    #[test]
    fn wheel_accumulates_high_resolution_deltas() {
        let mut n = 0;
        assert_eq!(super::steps(&mut n, 45), 0);
        assert_eq!(super::steps(&mut n, 75), 1);
        assert_eq!(super::steps(&mut n, -120), -1);
        assert_eq!(super::steps(&mut n, 240), 2);
        assert_eq!(n, 0);
    }
}
