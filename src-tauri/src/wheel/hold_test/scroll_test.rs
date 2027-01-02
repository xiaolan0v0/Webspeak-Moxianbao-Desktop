//! Opt-in Windows integration test. A second copy of the test executable
//! owns a blank surface under the cursor. Never aim at the user's apps.
use super::*;
use std::process::{Child, Command};

const FIXTURE_ENV: &str = "MXB_SCROLL_SURFACE";

#[test]
#[ignore = "Requires interactive Windows and a free Alt+1 binding"]
fn wheel_scroll_fallback() {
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
            main.eval("setSounds(27)").unwrap();
            let foreground = unsafe { GetForegroundWindow() };
            open(app, &wheel);
            let check = |page| {
                let expected =
                    format!("document.getElementById('page').textContent==='{page} / 4'");
                wait_for_state(&wheel, &expected);
                sleep(Duration::from_millis(65));
                assert_eq!(read(&wheel, &expected), "true");
            };
            check(1);
            assert_eq!(read(&wheel,"document.elementFromPoint(3,3)===document.body && document.getElementById('ring').getBoundingClientRect().width<=478"),"true");
            eprintln!(
                "scroll surface and dial: {}",
                read(
                    &wheel,
                    "[innerWidth,innerHeight,document.getElementById('ring').offsetWidth]"
                )
            );
            let dom = |y: i32| {
                wheel.eval(format!("document.body.dispatchEvent(new WheelEvent('wheel',{{clientX:3,clientY:3,deltaY:{y},altKey:true,bubbles:true,cancelable:true}}))")).unwrap()
            };
            // Both native listeners registered successfully but delivered nothing.
            dom(100);
            check(2);
            dom(-100);
            check(1);
            eprintln!("WebView fallback outside dial: 1 -> 2 -> 1");
            sleep(Duration::from_millis(130));
            let hwnd = wheel.hwnd().unwrap().0 as HWND;
            let window_tick = |delta: i16| {
                assert_ne!(
                    unsafe { PostMessageW(hwnd, WM_MOUSEWHEEL, (delta as u16 as usize) << 16, 0) },
                    0
                )
            };
            window_tick(-120);
            check(2);
            window_tick(120);
            check(1);
            eprintln!("WM_MOUSEWHEEL fallback: 1 -> 2 -> 1");
            sleep(Duration::from_millis(130));
            dom(100);
            window_tick(-120);
            check(2);
            eprintln!("same notch reported by both paths: only one page");
            assert_eq!(read(&main, "actions.length"), "0");
            assert_eq!(unsafe { GetForegroundWindow() }, foreground);
        },
        Some(FIXTURE),
    );
}

fn title(pid: u32) -> Vec<u16> {
    format!("魔仙堡 · 单击此处进行滚轮静音测试  {pid}")
        .encode_utf16()
        .chain([0])
        .collect()
}

fn surface() {
    let class: Vec<_> = "BUTTON".encode_utf16().chain([0]).collect();
    let pos = cursor().unwrap();
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            title(std::process::id()).as_ptr(),
            WS_OVERLAPPEDWINDOW,
            pos.x - 225,
            pos.y - 90,
            450,
            170,
            null_mut(),
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        assert!(!hwnd.is_null());
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
        );
        SetForegroundWindow(hwnd);
        let start = Instant::now();
        let mut msg = MSG::default();
        while IsWindow(hwnd) != 0 && start.elapsed() < Duration::from_secs(40) {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            sleep(Duration::from_millis(5));
        }
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
}

struct Surface(Child);
impl Surface {
    fn hwnd(&self) -> HWND {
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), title(self.0.id()).as_ptr());
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == self.0.id() {
                hwnd
            } else {
                null_mut()
            }
        }
    }
    fn send(&self, delta: i32) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    mouseData: delta as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    ..Default::default()
                },
            },
        };
        unsafe {
            let hwnd = self.hwnd();
            assert!(!hwnd.is_null());
            assert_eq!(GetForegroundWindow(), hwnd, "test surface lost focus");
            assert_eq!(
                WindowFromPoint(cursor().unwrap()),
                hwnd,
                "cursor outside test surface"
            );
            assert_eq!(SendInput(1, &input, size_of::<INPUT>() as i32), 1);
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        let hwnd = self.hwnd();
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "Interactive desktop: sends two notches only over the test's own foreground surface"]
fn wheel_os_scroll() {
    if std::env::var_os(FIXTURE_ENV).is_some() {
        return surface();
    }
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
            let target = Surface(
                Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "wheel::hold_test::scroll_test::wheel_os_scroll",
                        "--ignored",
                    ])
                    .env(FIXTURE_ENV, "1")
                    .spawn()
                    .unwrap(),
            );
            let start = Instant::now();
            while target.hwnd().is_null() || unsafe { GetForegroundWindow() } != target.hwnd() {
                assert!(
                    start.elapsed() < Duration::from_secs(32),
                    "test surface could not gain focus"
                );
                sleep(Duration::from_millis(15));
            }
            // Allow a manual activation click to finish before opening.
            sleep(Duration::from_millis(250));
            // Only the opener is posted. The scroll must come through Windows.
            notify_hotkey();
            wait_for_state(
                &wheel,
                "!document.body.hidden && document.getElementById('page').textContent==='1 / 2'",
            );
            let pos = cursor().unwrap();
            let size = wheel.outer_size().unwrap();
            wheel
                .set_position(tauri::PhysicalPosition::new(
                    pos.x - size.width as i32 - 16,
                    pos.y,
                ))
                .unwrap();
            sleep(Duration::from_millis(100));
            for (delta, page) in [(-120, 2), (120, 1)] {
                target.send(delta);
                wait_for_state(
                    &wheel,
                    &format!("document.getElementById('page').textContent==='{page} / 2'"),
                );
                sleep(Duration::from_millis(65));
                assert_eq!(
                    read(
                        &wheel,
                        &format!("document.getElementById('page').textContent==='{page} / 2'")
                    ),
                    "true"
                );
            }
            app.run_on_main_thread(|| {
                eprintln!(
                    "Windows background wheel hook delivered: {}",
                    SCROLL.with(|s| s.get().source == Some(ScrollSource::Hook))
                );
                confirm::button(WM_RBUTTONDOWN);
                key_up(VK_1);
            })
            .unwrap();
            wait_for_state(&wheel, "document.body.hidden");
            assert_eq!(read(&main, "actions.length"), "0");
            assert_eq!(unsafe { GetForegroundWindow() }, target.hwnd());
        },
        Some(FIXTURE),
    );
}
