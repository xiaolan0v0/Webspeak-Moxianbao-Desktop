//! Opt-in Windows integration test with an isolated profile. No microphone or voice channel.
use super::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tauri::WebviewWindow;

fn read(window: &WebviewWindow, script: &str) -> String {
    let (tx, rx) = mpsc::channel();
    window
        .eval_with_callback(script, move |json| {
            let _ = tx.send(json);
        })
        .unwrap();
    rx.recv_timeout(Duration::from_secs(4)).unwrap()
}

fn wait_for(app: &AppHandle, label: &str, script: &str) {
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
        "document.querySelector('#rows select')?.options.length > 2",
    );
    main.eval(
        r#"
        (async()=>{
          const run=keys=>window.__TAURI__.core.invoke('configure_keys',{keys});
          const ids=await run(['Ctrl+Alt+Shift+F10']);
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
        const capture=document.querySelector('#rows .shortcut');
        capture.click();
        capture.dispatchEvent(new KeyboardEvent('keydown',{
          key:'F10', ctrlKey:true, altKey:true, shiftKey:true, bubbles:true
        }));
    "#,
    )
    .unwrap();
    wait_for(
        app,
        MAIN,
        "document.querySelector('#rows .shortcut')?.textContent==='Ctrl+Alt+Shift+F10'",
    );
    main.eval(
        "document.getElementById('displayTab').click();document.getElementById('preview').click()",
    )
    .unwrap();
    wait_for(
        app,
        "voice",
        "document.querySelectorAll('.member').length===2 && !document.body.hidden",
    );
    wait_for(app,"lyrics","document.getElementById('line')?.textContent==='在魔仙堡，听见彼此' && !document.body.hidden");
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
}

#[test]
#[ignore = "Requires Windows, WebView2 and the deployed Moxianbao home page"]
fn desktop_channels_and_windows() {
    let app = tauri::Builder::default()
        .any_thread()
        .plugin(keys::plugin())
        .manage(keys::Active::default())
        .invoke_handler(tauri::generate_handler![
            keys::configure_keys,
            desktop::set_layer
        ])
        .setup(|app| {
            let profile = std::env::current_exe()?.with_file_name("integration-profile");
            writable(&profile)?;
            app.manage(Profile(profile.clone()));
            WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
                .data_directory(profile)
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
