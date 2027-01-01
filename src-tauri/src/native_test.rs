//! Opt-in Windows integration test with an isolated profile. No microphone or voice channel.
use super::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tauri::WebviewWindow;

pub(crate) fn read(window: &WebviewWindow, script: &str) -> String {
    let (tx, rx) = mpsc::channel();
    window
        .eval_with_callback(script, move |json| {
            let _ = tx.send(json);
        })
        .unwrap();
    rx.recv_timeout(Duration::from_secs(4)).unwrap()
}

pub(crate) fn wait_for(app: &AppHandle, label: &str, script: &str) {
    let start = Instant::now();
    loop {
        if let Some(window) = app.get_webview_window(label) {
            if read(&window, script) == "true" {
                break;
            }
            if start.elapsed() > Duration::from_secs(16) {
                let text=read(&window,"[document.getElementById('bridge')?.textContent,document.getElementById('notice')?.textContent,document.getElementById('error')?.textContent,document.getElementById('status')?.textContent]");
                panic!("Failed {label}: {script} {text}");
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(18),
            "Timeout on {label}: {script}"
        );
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn check_background(app: &AppHandle, main: &WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let target = WebviewWindowBuilder::new(
        app,
        "foreground-test",
        WebviewUrl::External("about:blank".parse().unwrap()),
    )
    .data_directory(app.state::<Profile>().0.clone())
    .title("魔仙堡 · 前台测试窗")
    .inner_size(900., 680.)
    .center()
    .build()
    .unwrap();
    // Exercise the real non-activating window without faking physical keys.
    // Timed hold and release are covered separately by gesture unit tests.
    let mut session = 1 << 31;
    main.eval(
        "document.getElementById('enabled').checked=true;document.getElementById('save').click()",
    )
    .unwrap();
    wait_for(
        app,
        MAIN,
        "!document.getElementById('panel').open && !document.getElementById('keyHint').hidden",
    );
    for mode in ["unfocused", "settings", "minimized", "hidden"] {
        if mode == "settings" {
            main.eval("document.getElementById('keys').click()")
                .unwrap();
            wait_for(app, MAIN, "document.getElementById('panel').open");
        }
        if mode == "minimized" {
            main.eval("document.getElementById('panel').close()")
                .unwrap();
            main.minimize().unwrap()
        }
        if mode == "hidden" {
            main.hide().unwrap()
        }
        target.set_focus().unwrap();
        std::thread::sleep(Duration::from_millis(800));
        let fg = unsafe { GetForegroundWindow() };
        assert!(!fg.is_null());
        assert_ne!(fg, main.hwnd().unwrap().0, "main still has focus");
        session += 1;
        desktop::show_wheel(app, session, None).unwrap();
        wait_for(app,"wheel","!document.body.hidden && document.getElementById('route').textContent.includes('预览')");
        let wheel = app.get_webview_window("wheel").unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(wheel.is_visible().unwrap(), "{mode}: wheel closed early");
        assert_eq!(unsafe { GetForegroundWindow() }, fg, "{mode}: lost focus");
        let pos = wheel.outer_position().unwrap();
        let size = wheel.outer_size().unwrap();
        let center = windows_sys::Win32::Foundation::POINT {
            x: pos.x + (size.width / 2) as i32,
            y: pos.y + (size.height / 2) as i32,
        };
        assert_eq!(
            unsafe { GetAncestor(WindowFromPoint(center), GA_ROOT) },
            wheel.hwnd().unwrap().0,
            "{mode}: wheel obscured"
        );
        wheel::dismiss(&wheel, Some(session)).unwrap();
        wait_for(app, "wheel", "document.body.hidden");
        assert!(!wheel.is_visible().unwrap(), "{mode}: wheel still visible");
    }
    let _ = target.destroy();
    main.show().unwrap();
    main.unminimize().unwrap();
    main.eval("document.getElementById('keys').click();document.getElementById('enabled').checked=false;document.getElementById('save').click()").unwrap();
    wait_for(app, MAIN, "document.getElementById('keyHint').hidden");
}

fn probe(app: &AppHandle) {
    let main = app.get_webview_window(MAIN).unwrap();
    wait_for(
        app,
        MAIN,
        "document.getElementById('bridge')?.textContent === '桌面功能已连接'",
    );
    main.eval("document.getElementById('keys').click()")
        .unwrap();
    wait_for(
        app,
        MAIN,
        "parseInt(document.querySelector('#total')?.textContent)>8",
    );
    main.eval(
        r#"
        (async()=>{
          const run=keys=>window.__TAURI__.core.invoke('configure_keys',{keys});
          const ids=await run(['Ctrl+Alt+Shift+Digit9']);
          let duplicate=false;
          try{await run(['Alt+KeyZ','Alt+KeyZ'])}catch{duplicate=true}
          await run([]);
          window.keysVerified=duplicate && ids.length===1;
        })().catch(e=>document.getElementById('error').textContent=String(e));
    "#,
    )
    .unwrap();
    wait_for(app, MAIN, "window.keysVerified===true");
    main.eval(
        r#"
        const capture=document.querySelector('#record');
        capture.click();
        capture.dispatchEvent(new KeyboardEvent('keydown',{
          code:'Digit9',key:'9', ctrlKey:true, altKey:true, shiftKey:true, bubbles:true
        }));
    "#,
    )
    .unwrap();
    wait_for(
        app,
        MAIN,
        "document.querySelector('#record')?.textContent==='Ctrl+Alt+Shift+9'",
    );
    // Test the non-activating wheel above a borderless full-screen WebView.
    main.show().unwrap();
    main.set_fullscreen(true).unwrap();
    main.set_focus().unwrap();
    wait_for(app, MAIN, "window.innerHeight>=screen.height-1");
    let foreground =
        || unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    // Windows may keep a different app in front of this automated test.
    // In either case the wheel must preserve the actual foreground window.
    let start = Instant::now();
    let target = main.hwnd().unwrap().0;
    while foreground() != target && start.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let before = foreground();
    assert!(!before.is_null());
    eprintln!("full-screen fixture active: {}", before == target);
    main.eval("document.getElementById('tryWheel').click()")
        .unwrap();
    wait_for(app,"wheel","document.querySelectorAll('.slot:not(:disabled)').length===8 && !document.body.hidden && document.getElementById('route').textContent.includes('预览')");
    let wheel = app.get_webview_window("wheel").unwrap();
    assert!(wheel.is_visible().unwrap());
    assert!(main.is_fullscreen().unwrap());
    assert_eq!(
        foreground(),
        before,
        "轮盘不应使全屏窗口失焦，轮盘 {:?}",
        wheel.hwnd().unwrap()
    );
    if before == target {
        assert_eq!(read(&main, "document.hasFocus()"), "true");
    }
    wait_for(
        app,
        "wheel",
        "document.querySelectorAll('.slot kbd')[0].textContent==='1'",
    );
    wheel
        .eval("window.dispatchEvent(new WheelEvent('wheel',{deltaY:100}))")
        .unwrap();
    wait_for(
        app,
        "wheel",
        "document.getElementById('page').textContent.startsWith('2 /')",
    );
    wheel
        .eval("window.dispatchEvent(new WheelEvent('wheel',{deltaY:-100}))")
        .unwrap();
    wait_for(
        app,
        "wheel",
        "document.getElementById('page').textContent.startsWith('1 /')",
    );
    wheel
        .eval("document.querySelector('.slot').click()")
        .unwrap();
    wait_for(
        app,
        MAIN,
        "document.getElementById('notice').textContent.includes('未播放')",
    );
    wait_for(app, "wheel", "document.body.hidden");
    main.eval("document.getElementById('tryWheel').click()")
        .unwrap();
    wait_for(
        app,
        "wheel",
        "!document.body.hidden && document.querySelector('.slot kbd').textContent==='1'",
    );
    assert_eq!(foreground(), before, "再次呼出轮盘时全屏窗口应保持前台");
    assert_eq!(
        read(&wheel, "!!document.querySelector('#stop, footer')"),
        "false"
    );
    main.eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'Digit1',key:'1'}))")
        .unwrap();
    wait_for(app, "wheel", "document.body.hidden");
    main.set_fullscreen(false).unwrap();
    check_background(app, &main);
    main.eval("document.getElementById('panel').close()")
        .unwrap();
    main.eval("document.getElementById('preview').click()")
        .unwrap();
    wait_for(
        app,
        "voice",
        "document.querySelectorAll('.member').length===2 && !document.body.hidden",
    );
    wait_for(app,"lyrics","document.getElementById('line')?.textContent==='在魔仙堡，听见彼此' && !document.body.hidden");
    wait_for(
        app,
        "lyrics",
        "document.getElementById('toolbar').shadowRoot?.querySelectorAll('.bar button').length===3",
    );
    main.minimize().unwrap();
    assert!(app
        .get_webview_window("voice")
        .unwrap()
        .is_visible()
        .unwrap());
    assert!(app
        .get_webview_window("lyrics")
        .unwrap()
        .is_visible()
        .unwrap());
    main.eval("document.getElementById('preview').click()")
        .unwrap();
    wait_for(app, "voice", "document.body.hidden");
    wait_for(app, "lyrics", "document.body.hidden");
    if std::env::var_os("MXB_CHECK_UI").is_some() {
        main.set_title("魔仙堡 · 轮盘交互测试").unwrap();
        main.unminimize().unwrap();
        main.set_focus().unwrap();
        for _ in 0..240 {
            if app.get_webview_window(MAIN).is_none() {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

#[test]
#[ignore = "Requires Windows, WebView2 and the deployed Moxianbao home page"]
fn desktop_channels_and_windows() {
    run(probe, None);
}

pub(crate) fn run(probe: fn(&AppHandle), fixture: Option<&'static str>) {
    let app = tauri::Builder::default()
        .any_thread()
        .plugin(keys::plugin())
        .manage(keys::Active::default())
        .invoke_handler(tauri::generate_handler![
            keys::configure_keys,
            desktop::set_layer
        ])
        .setup(move |app| {
            let folder = if fixture.is_some() {
                "wheel-test-profile"
            } else {
                "integration-profile"
            };
            let profile = std::env::current_exe()?.with_file_name(folder);
            writable(&profile)?;
            app.manage(Profile(profile.clone()));
            let mut main =
                WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()));
            if let Some(source) = fixture {
                // Even a hidden WebView can briefly claim activation on startup.
                main = main
                    .focused(false)
                    .focusable(false)
                    .on_web_resource_request(move |request, response| {
                        if request.uri().path() == "/shell.mjs" {
                            let original = String::from_utf8_lossy(response.body());
                            let script = original
                                .split_once("$(\"site\").onload=connect")
                                .map(|(shell, _)| format!("{shell}\n{source}"))
                                .unwrap_or_default();
                            response.headers_mut().remove("content-length");
                            *response.body_mut() = script.into_bytes().into();
                        }
                    });
            }
            main.data_directory(profile)
                .visible(false)
                .on_navigation(|u| local_page(u, "/index.html"))
                .build()?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| probe(&handle)))
                    .is_ok();
                handle.exit(if ok { 0 } else { 1 });
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap();
    assert_eq!(app.run_return(|_, _| {}), 0);
}
