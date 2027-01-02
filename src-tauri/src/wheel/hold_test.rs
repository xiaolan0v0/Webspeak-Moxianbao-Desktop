//! Timed, offline test of the real window, hold timer, renderer and shell.
//! Only the test UI thread sees synthetic key states. No system key events.
use super::*;
use crate::{
    native_test::{read, run, wait_for},
    MAIN,
};
use std::{cell::Cell, thread::sleep};
mod scroll_test;

thread_local! {
    static INPUT: Cell<Option<&'static [u16]>> = const { Cell::new(None) };
    static QUEUE: Cell<&'static [u16]> = const { Cell::new(&[]) };
}

pub(super) fn queue_state(key: u16) -> Option<bool> {
    INPUT.with(|input| {
        input
            .get()
            .map(|_| QUEUE.with(|keys| keys.get().contains(&key)))
    })
}

fn queued_input(app: &AppHandle, keys: &'static [u16]) {
    app.run_on_main_thread(move || QUEUE.with(|q| q.set(keys)))
        .unwrap();
}

pub(super) fn key_state(key: u16) -> Option<bool> {
    INPUT.with(|input| input.get().map(|keys| keys.contains(&key)))
}

pub(super) fn scripted() -> bool {
    INPUT.with(|input| input.get().is_some())
}

pub(super) fn observation(st: &Active) {
    if !scripted() {
        eprintln!(
            "hold visible={} elapsed={:?} seen={:#x} released={} selection={}",
            st.phase == Phase::Visible,
            st.start.elapsed(),
            st.hold.observed(),
            st.hold.released,
            st.aim.slot
        );
    }
}

const BINDING: &str = "Alt+Digit1";
const CHORD: &[u16] = &[VK_MENU, VK_1];
const FIXTURE: &str = r#"
cfg.enabled=true
cfg.wheel="Alt+Digit1"
window.setSounds=n=>{
  library=Array.from({length:n},(_,i)=>({key:"server:"+i,name:"测试音效 "+(i+1)}))
  page=0
  cacheWheel()
}
setSounds(11)
window.actions=[]
sounds={postMessage:m=>{if(m.type==="play"||m.type==="stop")window.actions.push(m)}}
status="connected";lastRoster=Date.now();catalog=true
setInterval(()=>{lastRoster=Date.now()},2000)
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
        if start.elapsed() >= Duration::from_secs(2) {
            let state=read(window,"window.actions??[document.getElementById('page')?.textContent,document.querySelector('.slot.active kbd')?.textContent,document.body.hidden]");
            panic!("timeout: {check}, state: {state}");
        }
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
                raw_motion(
                    st,
                    &RAWMOUSE {
                        lLastX: dx,
                        lLastY: dy,
                        ..Default::default()
                    },
                );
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
    // The main window can commit the previous mock action a frame before
    // the wheel WebView finishes hiding it. Wait for the new hold's frame.
    wait_for_state(wheel, "document.body.hidden");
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

    // Only move during the hold delay. The first visible frame must keep
    // the direction even if the game never exposes a desktop cursor.
    let start = press(app);
    loop {
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            ACTIVE.with(|s| {
                let mut active = s.borrow_mut();
                let ready = active.as_mut().is_some_and(|st| {
                    if st.phase != Phase::Pending {
                        return false;
                    }
                    raw_motion(
                        st,
                        &RAWMOUSE {
                            lLastX: 60,
                            ..Default::default()
                        },
                    );
                    true
                });
                tx.send(ready).unwrap();
            })
        })
        .unwrap();
        if rx.recv_timeout(Duration::from_secs(1)).unwrap() {
            break;
        }
        assert!(start.elapsed() < gesture::DELAY, "missed pending state");
        sleep(Duration::from_millis(2));
    }
    wait_for_state(&wheel, "!document.body.hidden && document.querySelector('.slot.active kbd')?.textContent==='3' && document.getElementById('pointer').style.transform==='rotate(90deg)'");
    eprintln!("cursorless flick during hold delay selected slot 3");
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
    wheel.eval("window.turns = new Set(); new MutationObserver(()=>turns.add(document.getElementById('pointer').style.transform)).observe(document.getElementById('pointer'),{attributes:true,attributeFilter:['style']})").unwrap();
    move_by(app, 0, 4);
    wait_for_state(
        &wheel,
        "document.querySelector('.slot.active kbd')?.textContent==='3' && document.getElementById('pointer').style.transform==='rotate(100.3deg)'",
    );
    assert_eq!(
        read(
            &wheel,
            "matchMedia('(prefers-reduced-motion: reduce)').matches || turns.size>1"
        ),
        "true"
    );
    eprintln!("arrow animation frames: {}", read(&wheel, "turns.size"));
    assert_eq!(read(&main, "actions.length"), "0");
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    app.run_on_main_thread(|| key_up(VK_1)).unwrap();
    close(app, &wheel, &[VK_MENU]);
    wait_for_state(&main, "actions.length===1 && actions[0].key==='server:2'");
    eprintln!("rightward flick released slot 3, foreground unchanged");

    open(app, &wheel);
    move_by(app, 0, -100);
    wait_for_state(&wheel, "!!document.querySelector('.slot.active')");
    move_by(app, 0, 22);
    wait_for_state(&wheel, "!document.querySelector('.slot.active')");
    close(app, &wheel, &[]);

    open(app, &wheel);
    move_by(app, -55, 0);
    wait_for_state(&wheel, "!!document.querySelector('.slot.active')");
    close(app, &wheel, &[VK_ESCAPE]);
    app.run_on_main_thread(|| key_up(VK_1)).unwrap();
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

    // A terminal click must not rearm the shortcut while Alt is still down.
    // This reproduces the partial keyboard state seen on the user's desktop.
    queued_input(app, &[VK_LMENU]);
    background_selection(app, &wheel);
    let cancelled = NEXT.load(Ordering::Relaxed);
    app.run_on_main_thread(|| confirm::button(WM_RBUTTONDOWN))
        .unwrap();
    wait_for_state(&wheel, "document.body.hidden");
    for _ in 0..12 {
        notify_hotkey();
        sleep(Duration::from_millis(30));
        assert!(
            !wheel.is_visible().unwrap(),
            "right click reopened while still held"
        );
    }
    assert_eq!(cancelled, NEXT.load(Ordering::Relaxed));
    queued_input(app, &[]);
    sleep(Duration::from_millis(105));
    assert_eq!(read(&main, "actions.length"), "4");
    eprintln!("right click ignored 12 repeat messages until Alt up; no action");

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
    app.run_on_main_thread(|| key_up(VK_1)).unwrap();

    // No WM_INPUT, keyboard hook or async key state. Exercise the full
    // release path using only the hotkey receiver's message queue.
    for (i, remaining) in [&[VK_LMENU][..], &[VK_1][..]].into_iter().enumerate() {
        queued_input(app, &[VK_LMENU, VK_1]);
        background_selection(app, &wheel);
        queued_input(app, remaining);
        wait_for_state(&wheel, "document.body.hidden");
        wait_for_state(
            &main,
            &format!(
                "actions.length==={} && actions.at(-1).key==='server:2'",
                6 + i
            ),
        );
        assert!(!wheel.is_visible().unwrap());
        check_hooks(app, false);
    }
    queued_input(app, &[]);
    eprintln!("message queue alone: releasing 1 or left Alt each played exactly once");

    // Some desktops expose only the modifier in the receiver's queue.
    // The shortcut worker can report Released within a few milliseconds.
    queued_input(app, &[VK_LMENU]);
    background_selection(app, &wheel);
    app.run_on_main_thread(|| {
        let (id, early) = ACTIVE.with(|s| {
            let active = s.borrow();
            let state = active.as_ref().unwrap();
            (
                state.trigger.unwrap().id,
                state.last_hotkey + Duration::from_millis(4),
            )
        });
        shortcut_up(id, early);
    })
    .unwrap();
    sleep(Duration::from_millis(85));
    assert!(wheel.is_visible().unwrap());
    queued_input(app, &[]);
    wait_for_state(
        &main,
        "actions.length===8 && actions.at(-1).key==='server:2'",
    );
    assert!(!wheel.is_visible().unwrap());
    eprintln!("Alt-only queue state ignored a 4ms release and confirmed once on Alt up");

    background_selection(app, &wheel);
    app.run_on_main_thread(|| shortcut_up(0, Instant::now()))
        .unwrap();
    sleep(Duration::from_millis(25));
    assert!(wheel.is_visible().unwrap());
    app.run_on_main_thread(|| {
        shortcut_up(
            Trigger::new(BINDING.parse().unwrap()).unwrap().id,
            Instant::now(),
        )
    })
    .unwrap();
    wait_for_state(
        &main,
        "actions.length===9 && actions.at(-1).key==='server:2'",
    );
    assert!(!wheel.is_visible().unwrap());
    eprintln!("matching late release from shortcut plugin ended an unreadable hold");

    background_selection(app, &wheel);
    // Exercise the same signed high word delivered to WH_MOUSE_LL, including
    // fine deltas and duplicate Raw Input. Never scroll the real desktop.
    app.run_on_main_thread(|| {
        for _ in 0..2 {
            confirm::wheel_delta((-60i16 as u32) << 16);
            scroll(ScrollSource::Raw, -60);
        }
    })
    .unwrap();
    wait_for_state(
        &wheel,
        "document.getElementById('page').textContent==='2 / 2'",
    );
    app.run_on_main_thread(|| confirm::wheel_delta(120 << 16))
        .unwrap();
    wait_for_state(
        &wheel,
        "document.getElementById('page').textContent==='1 / 2'",
    );
    app.run_on_main_thread(|| {
        confirm::wheel_delta((-120i16 as u32) << 16);
        confirm::key(WM_KEYUP, VK_1);
    })
    .unwrap();
    wait_for_state(
        &main,
        "actions.length===10 && actions.at(-1).key==='server:10'",
    );
    assert!(!wheel.is_visible().unwrap());
    eprintln!("wheel page change retained direction and released on the new page");
    page_and_cancel_cases(app, &main, &wheel);
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
}

fn page_and_cancel_cases(app: &AppHandle, main: &WebviewWindow, wheel: &WebviewWindow) {
    let expect_page = |n| {
        wait_for_state(
            wheel,
            &format!("document.getElementById('page').textContent==='{n} / 4'"),
        )
    };
    main.eval("setSounds(27)").unwrap();
    background_selection(app, wheel);
    expect_page(1);
    app.run_on_main_thread(|| {
        scroll(ScrollSource::Raw, 120);
        confirm::wheel_delta(120 << 16);
    })
    .unwrap();
    expect_page(4);
    app.run_on_main_thread(|| scroll(ScrollSource::Raw, -360))
        .unwrap();
    expect_page(3);
    app.run_on_main_thread(|| scroll(ScrollSource::Raw, 240))
        .unwrap();
    expect_page(1);
    let hwnd = wheel.hwnd().unwrap().0 as HWND;
    for (index, page) in [(10, 4), (11, 1)] {
        assert_ne!(unsafe { PostMessageW(hwnd, WM_HOTKEY, ID + index, 0) }, 0);
        expect_page(page);
    }
    app.run_on_main_thread(|| {
        scroll(ScrollSource::Raw, -240);
        confirm::button(WM_LBUTTONDOWN);
    })
    .unwrap();
    wait_for_state(
        main,
        "actions.length===11 && actions.at(-1).key==='server:18'",
    );
    let closed = NEXT.load(Ordering::Relaxed);
    for _ in 0..6 {
        notify_hotkey();
        sleep(Duration::from_millis(35));
    }
    assert_eq!(NEXT.load(Ordering::Relaxed), closed);
    assert!(!wheel.is_visible().unwrap());
    app.run_on_main_thread(|| confirm::key(WM_KEYUP, VK_1))
        .unwrap();
    eprintln!(
        "four pages: raw first, rapid reversal, wrap, page keys, click and repeated opener passed"
    );

    // Discard partial notches across sessions. A blank slot must not play
    // an item from the previous page, even if the direction stayed selected.
    background_selection(app, wheel);
    expect_page(3);
    app.run_on_main_thread(|| confirm::wheel_delta((-60i16 as u32) << 16))
        .unwrap();
    sleep(Duration::from_millis(45));
    expect_page(3);
    app.run_on_main_thread(|| confirm::button(WM_RBUTTONDOWN))
        .unwrap();
    wait_for_state(wheel, "document.body.hidden");
    app.run_on_main_thread(|| key_up(VK_1)).unwrap();
    background_selection(app, wheel);
    app.run_on_main_thread(|| confirm::wheel_delta((-60i16 as u32) << 16))
        .unwrap();
    sleep(Duration::from_millis(45));
    expect_page(3);
    app.run_on_main_thread(|| confirm::wheel_delta((-60i16 as u32) << 16))
        .unwrap();
    expect_page(4);
    move_by(app, -22, 80);
    wait_for_state(
        wheel,
        r#"!!document.querySelector('.slot.active:disabled:nth-child(5)')
        && !!document.querySelector('#wedges path.empty.active:nth-child(5)')
        && document.getElementById('pointer').getAttribute('visibility')==='visible'
        && document.getElementById('name').textContent==='空位'
        && Number(getComputedStyle(document.querySelector('.slot.active'), '::after').opacity) > .8"#,
    );
    app.run_on_main_thread(|| key_up(VK_1)).unwrap();
    wait_for_state(wheel, "document.body.hidden");
    assert_eq!(read(main, "actions.length"), "11");
    eprintln!("no partial notch leaked between holds; empty slot cancelled");

    main.eval("setSounds(1)").unwrap();
    open(app, wheel);
    move_by(app, 0, -60);
    wait_for_state(
        wheel,
        "document.querySelector('.slot.active kbd')?.textContent==='1'",
    );
    app.run_on_main_thread(|| confirm::wheel_delta(360 << 16))
        .unwrap();
    sleep(Duration::from_millis(45));
    assert_eq!(
        read(
            wheel,
            "document.getElementById('page').textContent==='1 / 1'"
        ),
        "true"
    );
    // Simulate timeout without leaving a window over the user's desktop.
    app.run_on_main_thread(|| ACTIVE.with(|s| s.borrow_mut().as_mut().unwrap().start -= TTL))
        .unwrap();
    wait_for_state(wheel, "document.body.hidden");
    assert_eq!(read(main, "actions.length"), "11");
    check_hooks(app, false);
    eprintln!("single-page scroll and timeout cancelled without replaying");
}

#[test]
#[ignore = "Requires an interactive Windows desktop and WebView2"]
fn wheel_hold_timing() {
    run(probe, Some(FIXTURE));
}

// Exercise the installed Windows shortcut and release handlers end to end.
// No fake key state, direct key-up calls or synthetic WM_HOTKEY messages.
// Aim is deterministic; playback still goes to the isolated mock soundboard.
#[test]
#[ignore = "Requires two real Alt+1 holds with another program in front"]
fn wheel_os_release() {
    run(
        |app| {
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
            assert!(!main.is_visible().unwrap());
            eprintln!("READY: keyboard via Windows, mock sounds");
            for count in 1..=2 {
                let start = Instant::now();
                while !wheel.is_visible().unwrap() {
                    assert!(
                        start.elapsed() < Duration::from_secs(45),
                        "waiting for Alt+1"
                    );
                    sleep(Duration::from_millis(5));
                }
                let foreground = unsafe { GetForegroundWindow() };
                assert_ne!(foreground, main.hwnd().unwrap().0);
                assert_ne!(foreground, wheel.hwnd().unwrap().0);
                move_by(app, 60, 0);
                wait_for_state(
                    &wheel,
                    "document.querySelector('.slot.active kbd')?.textContent==='3'",
                );
                eprintln!("AIMED {count}");
                let aimed = Instant::now();
                while wheel.is_visible().unwrap() && aimed.elapsed() < Duration::from_secs(3) {
                    sleep(Duration::from_millis(10));
                }
                if wheel.is_visible().unwrap() {
                    app.run_on_main_thread(|| {
                        ACTIVE.with(|s| {
                            if let Some(st) = s.borrow().as_ref() {
                                observation(st)
                            }
                        })
                    })
                    .unwrap();
                }
                sleep(Duration::from_millis(80));
                eprintln!(
                    "visible={} mock actions={}",
                    wheel.is_visible().unwrap(),
                    read(&main, "actions")
                );
                assert_eq!(
                    read(
                        &main,
                        &format!("actions.length==={count} && actions.at(-1).key==='server:2'")
                    ),
                    "true"
                );
                wait_for_state(&wheel, "document.body.hidden");
                assert!(!wheel.is_visible().unwrap());
                assert_eq!(unsafe { GetForegroundWindow() }, foreground);
                eprintln!("CONFIRMED {count}");
            }
            sleep(Duration::from_millis(100));
            assert_eq!(read(&main, "actions.length"), "2");
        },
        Some(FIXTURE),
    );
}
