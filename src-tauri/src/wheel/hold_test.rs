//! Timed, offline test of the real window, hold timer, renderer and shell.
//! Only the test UI thread sees synthetic key states. No system key events.
use super::*;
use crate::{
    keys,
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

const CHORD: &[u16] = &[VK_CONTROL, VK_MENU, VK_SHIFT, VK_9];
const FIXTURE: &str = r#"
cfg.enabled=true
cfg.wheel="Ctrl+Alt+Shift+Digit9"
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

fn press(app: &AppHandle) -> Instant {
    input(app, CHORD);
    let start = Instant::now();
    keys::pressed(app, "Ctrl+Alt+Shift+Digit9".parse().unwrap());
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
    let foreground = unsafe { GetForegroundWindow() };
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
    move_by(app, 60, 0);
    wait_for_state(
        &wheel,
        "document.querySelector('.slot.active kbd')?.textContent==='3'",
    );
    assert_eq!(read(&main, "actions.length"), "0");
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    close(app, &wheel, &[VK_CONTROL, VK_MENU, VK_SHIFT]);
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
    input(app, &[VK_CONTROL, VK_MENU, VK_SHIFT, VK_9, VK_NUMPAD2]);
    wait_for_state(
        &wheel,
        "document.querySelector('.slot.active kbd')?.textContent==='2'",
    );
    close(app, &wheel, &[VK_9]);
    wait_for_state(&main, "actions.length===2 && actions[1].key==='server:1'");
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    eprintln!("numpad 2 and modifier release ok, exactly two mock plays");
}

#[test]
#[ignore = "Requires an interactive Windows desktop and WebView2"]
fn wheel_hold_timing() {
    run(probe, Some(FIXTURE));
}
