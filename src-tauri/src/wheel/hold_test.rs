//! Timed, offline test of the real window, hold timer, renderer and shell.
//! Only the test UI thread sees synthetic key states. No system key events.
use super::*;
use crate::{
    native_test::{read, run, wait_for},
    MAIN,
};
use std::{cell::Cell, thread::sleep};

thread_local! {
    static INPUT: Cell<Option<&'static [u16]>> = const { Cell::new(None) };
}

pub(super) fn key_state(key: u16) -> Option<bool> {
    INPUT.with(|input| input.get().map(|keys| keys.contains(&key)))
}

const BINDING: &str = "Alt+Digit1";
const CHORD: &[u16] = &[VK_MENU, VK_1];
const FIXTURE: &str = r#"
cfg.enabled=true
cfg.wheel="Alt+Digit1"
library=Array.from({length:11},(_,i)=>({key:"server:"+i,name:"测试音效 "+(i+1)}))
window.actions=[]
sounds={postMessage:m=>{if(m.type==="play"||m.type==="stop")window.actions.push(m)}}
status="connected";lastRoster=Date.now();catalog=true
cacheWheel()
"#;

fn input(app: &AppHandle, keys: &'static [u16]) {
    app.run_on_main_thread(move || INPUT.with(|i| i.set(Some(keys))))
        .unwrap();
}

// Exercise Windows message dispatch and the registered shortcut plugin. Never
// send a key to the user's foreground program or another client instance.
fn notify_hotkey() {
    let class: Vec<_> = "global_hotkey_app".encode_utf16().chain([0]).collect();
    let trigger = Trigger::new(BINDING.parse().unwrap()).unwrap();
    let mut hwnd = null_mut();
    unsafe {
        loop {
            hwnd = FindWindowExW(null_mut(), hwnd, class.as_ptr(), std::ptr::null());
            assert!(!hwnd.is_null(), "test hotkey receiver missing");
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == std::process::id() {
                break;
            }
        }
        let lp = (u32::from(trigger.key) << 16) | trigger.mods;
        assert_ne!(
            PostMessageW(hwnd, WM_HOTKEY, trigger.id as usize, lp as isize),
            0
        );
    }
}

fn press(app: &AppHandle) -> Instant {
    input(app, CHORD);
    let start = Instant::now();
    notify_hotkey();
    start
}

fn wait_for_state(window: &WebviewWindow, check: &str) {
    let start = Instant::now();
    while read(window, check) != "true" {
        assert!(start.elapsed() < Duration::from_secs(2), "timeout: {check}");
        sleep(Duration::from_millis(3));
    }
}

fn open(app: &AppHandle, wheel: &WebviewWindow) {
    let start = press(app);
    while !wheel.is_visible().unwrap() {
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "wheel did not open"
        );
        sleep(Duration::from_millis(2));
    }
    let visible = start.elapsed();
    wait_for_state(wheel,"!document.body.hidden && document.body.classList.contains('hold') && !!document.querySelector('.slot span').textContent");
    eprintln!(
        "wheel visible at {visible:.1?}, DOM ready at {:.1?}",
        start.elapsed()
    );
    assert!(visible >= gesture::DELAY);
}

fn move_by(app: &AppHandle, dx: i32, dy: i32) {
    app.run_on_main_thread(move || {
        ACTIVE.with(|slot| {
            if let Some(st) = slot.borrow_mut().as_mut() {
                st.relative = true;
                st.aim.motion(dx, dy);
            }
        })
    })
    .unwrap();
}

fn close(app: &AppHandle, wheel: &WebviewWindow, keys: &'static [u16]) {
    let start = Instant::now();
    input(app, keys);
    wait_for_state(wheel, "document.body.hidden");
    assert!(!wheel.is_visible().unwrap());
    eprintln!("wheel closed after {:.1?}", start.elapsed());
}

// Model a background desktop with no readable async key state. Supply only
// relative motion, never a mouse event targeted at the wheel WebView.
fn background_selection(app: &AppHandle, wheel: &WebviewWindow) {
    input(app, &[]);
    notify_hotkey();
    wait_for_state(
        wheel,
        "!document.body.hidden && document.body.classList.contains('hold')",
    );
    move_by(app, 60, 0);
    wait_for_state(
        wheel,
        "document.querySelector('.slot.active kbd')?.textContent==='3'",
    );
}

fn check_hooks(app: &AppHandle, expected: bool) {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let active = ACTIVE.with(|s| {
            s.borrow()
                .as_ref()
                .and_then(|st| st.watch.as_ref())
                .is_some_and(|w| w.has_keyboard() && w.has_buttons())
        });
        tx.send((active, confirm::pending().is_none())).unwrap();
    })
    .unwrap();
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        (expected, true)
    );
}

fn probe(app: &AppHandle) {
    wait_for(
        app,
        MAIN,
        "!document.getElementById('keyHint').hidden && !!window.actions",
    );
    let main = app.get_webview_window(MAIN).unwrap();
    let wheel = app.get_webview_window("wheel").unwrap();
    wait_for(
        app,
        "wheel",
        "document.querySelectorAll('.slot').length===8",
    );
    // Wait for startup activation to settle without switching the user's app.
    let start = Instant::now();
    let foreground = loop {
        let fg = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(fg, &mut pid);
        }
        if pid != 0 && pid != std::process::id() {
            sleep(Duration::from_millis(120));
            if unsafe { GetForegroundWindow() } == fg {
                break fg;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "no stable external foreground window, pid={pid}, test pid={}",
            std::process::id()
        );
        sleep(Duration::from_millis(25));
    };
    eprintln!("Alt+1 registered, separate process in foreground");
    wheel.eval("window.hideCount=0; new MutationObserver(()=>{if(document.body.hidden)window.hideCount++}).observe(document.body,{attributes:true,attributeFilter:['hidden']})").unwrap();
    assert!(!foreground.is_null());
    assert!(!main.is_visible().unwrap());

    // A brief tap must not flash the window or send an action.
    let start = press(app);
    sleep(Duration::from_millis(40));
    input(app, &[]);
    while start.elapsed() < Duration::from_millis(145) {
        assert!(!wheel.is_visible().unwrap(), "tap flashed the wheel");
        sleep(Duration::from_millis(4));
    }
    assert_eq!(read(&main, "actions.length"), "0");
    eprintln!("short tap stayed hidden");

    open(app, &wheel);
    let session = NEXT.load(Ordering::Relaxed);
    for _ in 0..8 {
        notify_hotkey();
        sleep(Duration::from_millis(33));
    }
    assert_eq!(
        NEXT.load(Ordering::Relaxed),
        session,
        "repeat notifications reopened the same hold"
    );
    assert!(wheel.is_visible().unwrap());
    assert_eq!(read(&wheel, "hideCount"), "0");
    eprintln!("repeated WM_HOTKEY kept the same session with no hidden frames");
    move_by(app, 60, 0);
    wait_for_state(
        &wheel,
        "document.querySelector('.slot.active kbd')?.textContent==='3'",
    );
    assert_eq!(read(&main, "actions.length"), "0");
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    app.run_on_main_thread(|| key_up(VK_1)).unwrap();
    close(app, &wheel, &[VK_MENU]);
    wait_for_state(&main, "actions.length===1 && actions[0].key==='server:2'");
    eprintln!("rightward flick released slot 3, foreground unchanged");

    open(app, &wheel);
    move_by(app, 0, -55);
    wait_for_state(&wheel, "!!document.querySelector('.slot.active')");
    move_by(app, 0, 55);
    wait_for_state(&wheel, "!document.querySelector('.slot.active')");
    close(app, &wheel, &[]);

    open(app, &wheel);
    move_by(app, -55, 0);
    wait_for_state(&wheel, "!!document.querySelector('.slot.active')");
    close(app, &wheel, &[VK_ESCAPE]);
    assert_eq!(read(&main, "actions.length"), "1");
    eprintln!("neutral and Escape both cancelled");

    open(app, &wheel);
    input(app, &[VK_MENU, VK_1, VK_NUMPAD2]);
    wait_for_state(
        &wheel,
        "document.querySelector('.slot.active kbd')?.textContent==='2'",
    );
    close(app, &wheel, &[VK_1]);
    wait_for_state(&main, "actions.length===2 && actions[1].key==='server:1'");
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    eprintln!("numpad 2 and modifier release ok, exactly two mock plays");

    // Model a background keyboard whose async state is unavailable.
    // Only a matching key-up should end the hold. Keep the actual window
    // and hotkey dispatch active through the full auto-repeat interval.
    input(app, &[]);
    let start = Instant::now();
    notify_hotkey();
    wait_for_state(
        &wheel,
        "!document.body.hidden && document.body.classList.contains('hold')",
    );
    let session = NEXT.load(Ordering::Relaxed);
    let hidden_before = read(&wheel, "hideCount");
    eprintln!(
        "background without async state: DOM ready at {:.1?}",
        start.elapsed()
    );
    for index in 0..20 {
        notify_hotkey();
        sleep(Duration::from_millis(33));
        assert_eq!(
            unsafe { GetForegroundWindow() },
            foreground,
            "foreground changed during repeat {index}"
        );
        assert!(
            wheel.is_visible().unwrap(),
            "wheel hidden at repeat {index}"
        );
    }
    assert_eq!(session, NEXT.load(Ordering::Relaxed));
    assert_eq!(read(&wheel, "hideCount"), hidden_before);
    app.run_on_main_thread(|| key_up(VK_6)).unwrap();
    move_by(app, 0, 60);
    wait_for_state(
        &wheel,
        "document.querySelector('.slot.active kbd')?.textContent==='5'",
    );
    assert_eq!(read(&main, "actions.length"), "2");
    let release = Instant::now();
    check_hooks(app, true);
    app.run_on_main_thread(|| confirm::key(WM_SYSKEYUP, VK_LMENU))
        .unwrap();
    wait_for_state(&main, "actions.length===3 && actions[2].key==='server:4'");
    assert!(!wheel.is_visible().unwrap());
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    eprintln!(
        "20 repeats in background, no focus change, matching key-up committed once in {:.1?}",
        release.elapsed()
    );
    check_hooks(app, false);

    background_selection(app, &wheel);
    app.run_on_main_thread(|| {
        confirm::button(WM_LBUTTONDOWN);
        confirm::button(WM_LBUTTONDOWN);
        confirm::key(WM_SYSKEYUP, VK_1);
    })
    .unwrap();
    wait_for_state(&main, "actions.length===4 && actions[3].key==='server:2'");
    wait_for_state(&wheel, "document.body.hidden");
    assert!(!wheel.is_visible().unwrap());
    check_hooks(app, false);
    eprintln!("background left click, duplicate click and release committed once");

    for cancel in [true, false] {
        background_selection(app, &wheel);
        app.run_on_main_thread(move || {
            if cancel {
                confirm::button(WM_RBUTTONDOWN);
            } else {
                confirm::key(WM_SYSKEYDOWN, VK_ESCAPE);
            }
            confirm::key(WM_KEYUP, VK_1);
        })
        .unwrap();
        wait_for_state(&wheel, "document.body.hidden");
        assert!(!wheel.is_visible().unwrap());
        assert_eq!(read(&main, "actions.length"), "4");
    }
    eprintln!("background right click and Escape cancelled without waiting for timeout");

    background_selection(app, &wheel);
    wheel
        .eval("window.dispatchEvent(new MouseEvent('mousedown',{button:0}))")
        .unwrap();
    wait_for_state(&main, "actions.length===5 && actions[4].key==='server:2'");
    wait_for_state(&wheel, "document.body.hidden");
    assert!(!wheel.is_visible().unwrap());
    check_hooks(app, false);
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    eprintln!("in-window click fallback confirmed the same slot with no focus change");
}

#[test]
#[ignore = "Requires an interactive Windows desktop and WebView2"]
fn wheel_hold_timing() {
    run(probe, Some(FIXTURE));
}
