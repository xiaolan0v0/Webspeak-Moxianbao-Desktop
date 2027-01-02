//! Track motion during a hold. Only the visible wheel accepts selection controls.
mod confirm;
mod gesture;
#[cfg(test)]
mod hold_test;
use gesture::{Aim, Hold, Step, Trigger};
use std::{
    cell::{Cell, RefCell},
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::Shortcut;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    UI::{
        Input::{KeyboardAndMouse::*, *},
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
    #[cfg(test)]
    if let Some(pressed) = hold_test::key_state(key) {
        return pressed;
    }
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn queued(key: u16) -> bool {
    #[cfg(test)]
    if let Some(pressed) = hold_test::queue_state(key) {
        return pressed;
    }
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

fn binding_state(trigger: Trigger) -> u32 {
    trigger.pressed(down) | (trigger.pressed(queued) << 8)
}

#[derive(Clone, Copy)]
pub struct Press {
    trigger: Trigger,
    at: Instant,
    initial: u32,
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
// The shell assigns low IDs to previews. Shortcut sessions use
// the upper half so delayed WebView callbacks cannot close a newer wheel.
const NATIVE: u32 = 1 << 31;
static NEXT: AtomicU32 = AtomicU32::new(0);
#[derive(PartialEq, Eq, Clone, Copy)]
enum Phase {
    Pending,
    Visible,
    AwaitRelease,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum ScrollSource {
    Hook,
    Raw,
    Window,
}

// Multiple Windows paths can report the same notch. Select the first path
// that actually delivers a delta, not the first successful registration.
#[derive(Clone, Copy, Default)]
struct Scroll {
    source: Option<ScrollSource>,
    remainder: i32,
    ticks: i32,
}
impl Scroll {
    fn push(&mut self, source: ScrollSource, delta: i16) {
        if delta == 0 || *self.source.get_or_insert(source) != source {
            return;
        }
        self.ticks += steps(&mut self.remainder, delta);
    }
}
thread_local! {
    static SCROLL: Cell<Scroll> = Cell::new(Scroll::default());
}
fn scroll(source: ScrollSource, delta: i16) {
    SCROLL.with(|slot| {
        let mut state = slot.get();
        state.push(source, delta);
        slot.set(state);
    })
}
fn wheel_message(source: ScrollSource, message: u32, data: u32) {
    if confirm::pending().is_some() || confirm::key_released() {
        return;
    }
    let delta = (data >> 16) as i16;
    match message {
        WM_MOUSEWHEEL => scroll(source, delta),
        WM_MOUSEHWHEEL => scroll(source, delta.saturating_neg()),
        _ => {}
    }
}
fn flush_scroll(st: &Active) {
    let ticks = SCROLL.with(|slot| {
        let mut state = slot.get();
        let ticks = std::mem::take(&mut state.ticks);
        slot.set(state);
        ticks
    });
    for _ in 0..ticks.unsigned_abs() {
        emit(st, if ticks > 0 { 12 } else { 13 });
    }
}

struct Active {
    app: AppHandle,
    session: u32,
    foreground: HWND,
    mouse: Option<RAWINPUTDEVICE>,
    keyboard: Option<RAWINPUTDEVICE>,
    watch: Option<confirm::Watch>,
    left_down: bool,
    hold: Hold,
    registered: u32,
    selection: SelectionKeys,
    start: Instant,
    last_hotkey: Instant,
    phase: Phase,
    trigger: Option<Trigger>,
    aim: Aim,
    sent: (u8, u16),
    relative: bool,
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
pub fn begin_hold(app: &AppHandle, key: Shortcut) -> tauri::Result<()> {
    let at = Instant::now();
    // Repeated WM_HOTKEY notifications must not interrupt the pending
    // threshold or hide, move and re-create the wheel under the pointer.
    if ACTIVE.with(|slot| {
        let mut active = slot.borrow_mut();
        let Some(st) = active
            .as_mut()
            .filter(|st| st.trigger.is_some_and(|t| t.id == key.id()))
        else {
            return false;
        };
        if st.phase == Phase::AwaitRelease && (st.hold.released || confirm::key_released()) {
            return false;
        }
        st.last_hotkey = at;
        true
    }) {
        return Ok(());
    }
    let session = NATIVE | NEXT.fetch_add(1, Ordering::Relaxed);
    let Some(trigger) = Trigger::new(key) else {
        return Ok(());
    };
    // Sample on receipt of WM_HOTKEY, before positioning the WebView.
    let press = Press {
        trigger,
        at,
        initial: binding_state(trigger),
    };
    #[cfg(test)]
    if !hold_test::scripted() {
        eprintln!("hotkey down state {:#x}", press.initial);
    }
    super::desktop::show_wheel(app, session, Some(press))
}

// global-hotkey 0.8 polls the main key on its own worker. An immediate
// Released can mean the worker couldn't read the keyboard at all. Reject
// those, stale callbacks and releases that contradict a held primary key.
pub(crate) fn shortcut_up(id: u32, at: Instant) {
    ACTIVE.with(|slot| {
        let mut active = slot.borrow_mut();
        let Some(st) = active.as_mut() else { return };
        #[cfg(test)]
        if !hold_test::scripted() {
            eprintln!(
                "plugin release at {:?} matching={}",
                at.saturating_duration_since(st.last_hotkey),
                st.trigger.is_some_and(|t| t.id == id)
            );
        }
        if st.trigger.is_some_and(|t| t.id == id && !down(t.key))
            && at.saturating_duration_since(st.last_hotkey) >= gesture::DELAY
        {
            st.hold.released = true;
        }
    })
}

// Save and restore Tao's original registration for each device. The keyboard
// is requested only between the configured hotkey and its release/cancel.
const MOUSE: u16 = 2;
const KEYBOARD: u16 = 6;
unsafe fn temporary_input(hwnd: HWND, usage: u16) -> Option<RAWINPUTDEVICE> {
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    let mut devices = [RAWINPUTDEVICE::default(); 64];
    let mut count = devices.len() as u32;
    let n = GetRegisteredRawInputDevices(devices.as_mut_ptr(), &mut count, size) as usize;
    let old = devices
        .get(..n)?
        .iter()
        .find(|d| d.usUsagePage == 1 && d.usUsage == usage)
        .copied()
        .unwrap_or(RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: usage,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: null_mut(),
        });
    let request = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: usage,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    (RegisterRawInputDevices(&request, 1, size) != 0).then_some(old)
}

unsafe fn release_controls(hwnd: HWND, state: &mut Active) {
    for i in 0..KEYS.len() {
        if state.registered & (1 << i) != 0 {
            UnregisterHotKey(hwnd, (ID + i) as i32);
        }
    }
    state.registered = 0;
    if let Some(previous) = state.mouse.take() {
        RegisterRawInputDevices(&previous, 1, size_of::<RAWINPUTDEVICE>() as u32);
    }
    if let Some(watch) = state.watch.as_mut() {
        watch.stop_mouse();
    }
}

unsafe fn detach(hwnd: HWND) -> Option<Active> {
    let mut state = ACTIVE.with(|slot| slot.take())?;
    #[cfg(test)]
    hold_test::observation(&state);
    KillTimer(hwnd, ID);
    release_controls(hwnd, &mut state);
    drop(state.watch.take());
    if let Some(previous) = state.keyboard {
        RegisterRawInputDevices(&previous, 1, size_of::<RAWINPUTDEVICE>() as u32);
    }
    RemoveWindowSubclass(hwnd, Some(messages), ID);
    Some(state)
}

unsafe fn stop(hwnd: HWND, notify: bool) {
    let Some(state) = detach(hwnd) else {
        return;
    };
    if notify && state.phase == Phase::Visible {
        ShowWindow(hwnd, SW_HIDE);
        emit(&state, 9);
    }
}

// Finish exactly once. A click may occur long before Alt+1 is released.
// Let the keyboard finish that hold without allowing it to reopen the UI.
unsafe fn finish(hwnd: HWND, selection: Option<u8>) {
    let result = ACTIVE.with(|cell| {
        let mut active = cell.borrow_mut();
        let st = active.as_mut()?;
        if st.phase != Phase::Visible {
            return None;
        }
        let wait = st.trigger.is_some()
            && !st.hold.released
            && !confirm::key_released()
            && st.start.elapsed() < TTL;
        if wait {
            st.phase = Phase::AwaitRelease;
            release_controls(hwnd, st);
        }
        Some((st.app.clone(), st.session, wait))
    });
    let Some((app, session, wait)) = result else {
        return;
    };
    if !wait {
        detach(hwnd);
    }
    ShowWindow(hwnd, SW_HIDE);
    let _ = app.emit_to("wheel", "wheel-closed", session);
    if let Some(slot) = selection {
        let _ = app.emit_to("main", "wheel-release", (session, slot));
    } else {
        let _ = app.emit_to("main", "wheel-control", (session, 9));
    }
}

fn steps(remainder: &mut i32, delta: i16) -> i32 {
    *remainder += i32::from(delta);
    let ticks = *remainder / 120;
    *remainder %= 120;
    ticks
}
fn modifiers() -> u32 {
    let mut mods = 0;
    for (key, flag) in [
        (VK_MENU, MOD_ALT),
        (VK_CONTROL, MOD_CONTROL),
        (VK_SHIFT, MOD_SHIFT),
        (VK_LWIN, MOD_WIN),
        (VK_RWIN, MOD_WIN),
    ] {
        if down(key) {
            mods |= flag;
        }
    }
    mods
}

// Keep a manual settings preview clickable. Only a held shortcut drives the
// virtual pointer. Both paths use the same native, non-activating window.
fn select(state: &mut Active, code: i32) {
    if state.trigger.is_some() && (1..=8).contains(&code) {
        confirm::take_motion(false);
        state.aim.select(code as u8);
        highlight(state);
    } else {
        emit(state, code);
    }
}

fn highlight(state: &mut Active) {
    let pointer = state.aim.pointer();
    if state.sent != pointer {
        state.sent = pointer;
        let _ = state
            .app
            .emit_to("wheel", "wheel-aim", (state.session, pointer.0, pointer.1));
    }
}

fn cursor() -> Option<POINT> {
    #[cfg(test)]
    if hold_test::scripted() {
        return None;
    }
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some(point)
}

// Relative packets are independent of the game's clipped or re-centred
// desktop cursor. Keep the initial flick even before the hold delay expires.
fn raw_motion(st: &mut Active, mouse: &RAWMOUSE) {
    if st.trigger.is_none()
        || st.phase == Phase::AwaitRelease
        || st.hold.released
        || confirm::pending().is_some()
        || mouse.usFlags & MOUSE_MOVE_ABSOLUTE != 0
        || (mouse.lLastX == 0 && mouse.lLastY == 0)
    {
        return;
    }
    if !st.relative {
        st.relative = true;
        confirm::stop_tracking();
    }
    st.aim.motion(mouse.lLastX, mouse.lLastY);
}

fn valid_focus(state: &mut Active, hwnd: HWND, fg: HWND) -> bool {
    if fg.is_null() {
        return state.foreground.is_null();
    }
    if state.foreground.is_null() && fg != hwnd {
        state.foreground = fg;
    }
    fg == state.foreground || fg == hwnd
}

unsafe fn tick(hwnd: HWND, st: &mut Active) -> Step {
    let elapsed = st.start.elapsed();
    let visible = st.phase == Phase::Visible;
    if elapsed >= TTL || (visible && IsWindowVisible(hwnd) == 0) {
        return Step::Cancel;
    }
    st.hold.released |= confirm::key_released();
    if st.phase == Phase::AwaitRelease {
        let Some(trigger) = st.trigger else {
            return Step::Cancel;
        };
        // If the entire chord was unreadable and no key-up arrives, allow
        // a fresh attempt after a quiet interval beyond keyboard repeat delay.
        let held = st.hold.sample(true, binding_state(trigger), elapsed);
        if !held
            || (st.hold.observed() == 0 && st.last_hotkey.elapsed() > Duration::from_millis(1300))
        {
            return Step::Cancel;
        }
        return Step::Wait;
    }
    // Windows may return NULL for one frame during activation. Never commit
    // or restart a wheel in that gap. A real foreground switch still cancels.
    let mut clicked = false;
    let fg = match confirm::pending() {
        Some(confirm::End::Cancel) => return Step::Cancel,
        Some(confirm::End::Confirm(fg)) => {
            clicked = true;
            fg
        }
        None => GetForegroundWindow(),
    };
    if fg.is_null() && !st.foreground.is_null() && !st.hold.released && !clicked {
        return Step::Wait;
    }
    if !valid_focus(st, hwnd, fg) {
        return Step::Cancel;
    }
    if visible {
        // Commit outstanding notches before dispatching a same-frame release.
        flush_scroll(st);
    }
    let mods = modifiers();
    if let Some(trigger) = st.trigger {
        if visible {
            // Do not commit if the mouse was already down before opening.
            let left = down(VK_LBUTTON);
            clicked |= left && !st.left_down;
            st.left_down = left;
        }
        if visible && !st.relative {
            let (dx, dy) = confirm::take_motion(!st.hold.released && !clicked);
            if dx != 0 || dy != 0 {
                st.aim.motion(dx, dy);
            }
        }
        let held = st.hold.sample(
            st.keyboard.is_some() || st.watch.as_ref().is_some_and(confirm::Watch::has_keyboard),
            binding_state(trigger),
            elapsed,
        );
        let cancel = down(VK_ESCAPE) || down(VK_RBUTTON) || down(VK_TAB) || (mods & MOD_WIN != 0);
        st.hold.released |= !held;
        let step = gesture::step(visible, elapsed, held && !clicked, cancel, st.aim.slot);
        // A short tap near the threshold should never flash while waiting
        // for a second sample on a keyboard without key-up notifications.
        if step == Step::Open && st.hold.waiting_for_up() {
            return Step::Wait;
        }
        if step != Step::Wait || !visible {
            return step;
        }
    }
    // Keep WM_HOTKEY for short taps and sample edges for missed messages.
    let pressed = digits(st.registered);
    let extra = mods != st.trigger.map_or(0, |t| t.mods);
    if let Some(code) = st.selection.sample(pressed, extra) {
        select(st, code);
    }
    highlight(st);
    Step::Wait
}

unsafe fn show(hwnd: HWND) {
    let inputs = ACTIVE.with(|slot| {
        let mut active = slot.borrow_mut();
        let st = active.as_mut()?;
        SCROLL.with(|slot| slot.set(Scroll::default()));
        if st.mouse.is_none() {
            st.mouse = temporary_input(hwnd, MOUSE);
        }
        if let Some(watch) = st.watch.as_mut() {
            st.left_down = down(VK_LBUTTON);
            watch.watch_buttons(!st.relative);
        }
        let mods = st.trigger.map_or(0, |t| t.mods);
        for (i, &key) in KEYS.iter().enumerate() {
            // Never compete with the opener (especially the 1 in Alt+1).
            if st.trigger.is_some_and(|trigger| trigger.key == key) {
                continue;
            }
            if RegisterHotKey(hwnd, (ID + i) as i32, MOD_NOREPEAT | mods, u32::from(key)) != 0 {
                st.registered |= 1 << i;
            }
        }
        st.selection.held = digits(st.registered);
        st.phase = Phase::Visible;
        highlight(st);
        #[cfg(test)]
        hold_test::observation(st);
        Some((
            st.app.clone(),
            (
                st.session,
                available(st.registered),
                st.mouse.is_some() || st.watch.as_ref().is_some_and(confirm::Watch::has_buttons),
                st.trigger.map(|t| t.id),
            ),
        ))
    });
    let Some((app, inputs)) = inputs else {
        return;
    };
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
    if inputs.0 & NATIVE != 0 {
        let _ = app.emit_to("wheel", "wheel-show", inputs);
    }
    let _ = app.emit_to("main", "wheel-inputs", inputs);
}

fn key_up(key: u16) {
    ACTIVE.with(|slot| {
        let mut active = slot.borrow_mut();
        let Some(st) = active.as_mut() else {
            return;
        };
        if st.trigger.is_some_and(|t| t.released_by(key)) {
            st.hold.released = true;
        }
    });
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
            let step =
                ACTIVE.with(|s| s.borrow_mut().as_mut().map(|st| (tick(hwnd, st), st.phase)));
            match step {
                Some((Step::Open, _)) => show(hwnd),
                Some((Step::Release(slot), _)) => finish(hwnd, Some(slot)),
                Some((Step::Cancel, Phase::Visible)) => finish(hwnd, None),
                Some((Step::Cancel, _)) => stop(hwnd, false),
                _ => {}
            }
            return 0;
        }
        WM_HOTKEY if (ID..ID + KEYS.len()).contains(&wp) => {
            if wp == ID + 9 {
                finish(hwnd, None);
                return 0;
            }
            ACTIVE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    let index = wp - ID;
                    if !st.hold.released
                        && confirm::pending().is_none()
                        && st.registered & (1 << index) != 0
                        && valid_focus(st, hwnd, GetForegroundWindow())
                    {
                        if let Some(code) = st.selection.hotkey(index) {
                            select(st, code);
                        }
                    }
                }
            });
            return 0;
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            if ACTIVE.with(|s| {
                s.try_borrow().is_ok_and(|state| {
                    state
                        .as_ref()
                        .is_some_and(|st| st.phase == Phase::Visible && !st.hold.released)
                })
            }) {
                wheel_message(ScrollSource::Window, msg, wp as u32);
                return 0;
            }
        }
        WM_INPUT => {
            #[cfg(test)]
            if hold_test::scripted() {
                return DefSubclassProc(hwnd, msg, wp, lp);
            }
            let mut raw = RAWINPUT::default();
            let mut len = size_of::<RAWINPUT>() as u32;
            let n = GetRawInputData(
                lp as _,
                RID_INPUT,
                (&mut raw as *mut RAWINPUT).cast(),
                &mut len,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if n != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD {
                let keyboard = raw.data.keyboard;
                if u32::from(keyboard.Flags) & RI_KEY_BREAK != 0 {
                    key_up(keyboard.VKey);
                }
            }
            if n != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE {
                let mouse = raw.data.mouse;
                let button = mouse.Anonymous.Anonymous;
                let flags = u32::from(button.usButtonFlags);
                if flags & RI_MOUSE_RIGHT_BUTTON_DOWN != 0 {
                    finish(hwnd, None);
                } else {
                    ACTIVE.with(|s| {
                        let mut active = s.borrow_mut();
                        let Some(st) = active.as_mut() else {
                            return;
                        };
                        raw_motion(st, &mouse);
                        if st.phase != Phase::Visible
                            || st.hold.released
                            || confirm::pending().is_some()
                        {
                            return;
                        }
                        if st.trigger.is_some() && flags & RI_MOUSE_LEFT_BUTTON_DOWN != 0 {
                            confirm::confirm();
                            return;
                        }
                        if flags & RI_MOUSE_WHEEL != 0 {
                            scroll(ScrollSource::Raw, button.usButtonData as i16);
                        } else if flags & RI_MOUSE_HWHEEL != 0 {
                            scroll(
                                ScrollSource::Raw,
                                (button.usButtonData as i16).saturating_neg(),
                            );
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
            finish(handle as HWND, None);
        }
    })
}

pub fn attach(w: &WebviewWindow, session: u32, press: Option<Press>) -> tauri::Result<()> {
    let handle = w.hwnd()?.0 as usize;
    let app = w.app_handle().clone();
    w.run_on_main_thread(move || unsafe {
        let hwnd = handle as HWND;
        stop(hwnd, true);
        let trigger = press.map(|p| p.trigger);
        let start = press.map_or_else(Instant::now, |p| p.at);
        if SetWindowSubclass(hwnd, Some(messages), ID, 0) == 0 {
            let _ = app.emit_to("main", "wheel-control", (session, 9));
            return;
        }
        let state = Active {
            app,
            session,
            foreground: GetForegroundWindow(),
            mouse: trigger.and_then(|_| temporary_input(hwnd, MOUSE)),
            keyboard: trigger.and_then(|_| temporary_input(hwnd, KEYBOARD)),
            watch: trigger.map(confirm::Watch::start),
            left_down: false,
            hold: Hold::start(press.map_or(0, |p| p.initial)),
            registered: 0,
            selection: SelectionKeys::default(),
            start,
            last_hotkey: start,
            phase: Phase::Pending,
            trigger,
            aim: Aim::default(),
            sent: (0, 0),
            relative: false,
        };
        ACTIVE.with(|slot| slot.replace(Some(state)));
        if SetTimer(hwnd, ID, USER_TIMER_MINIMUM, None) == 0 {
            stop(hwnd, true);
            return;
        }
        if trigger.is_none() {
            show(hwnd);
        }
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

    #[test]
    fn one_scroll_stream_per_open_in_either_delivery_order() {
        for (first, second) in [
            (ScrollSource::Hook, ScrollSource::Raw),
            (ScrollSource::Raw, ScrollSource::Hook),
        ] {
            let mut scroll = Scroll::default();
            scroll.push(second, 0);
            for delta in [-30, -90, -120, 120, 240] {
                scroll.push(first, delta);
                scroll.push(second, delta);
            }
            assert_eq!(scroll.ticks, 1);
            assert_eq!(scroll.remainder, 0);
        }
    }
}
