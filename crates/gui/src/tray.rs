//! 트레이는 창에서 고른 PC와 관계없이 이 PC만 다룬다.
use std::time::Duration;

use client::Client;
use client::contract::{Ask, Kind, Overview, PRODUCT_NAME, Scope, Stop};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_notification::NotificationExt;

use crate::{Connection, Hidden, program, wake};

pub const ID: &str = "local";
const PAUSE: &str = "모두 일시정지";
const RESUME: &str = "모두 이어서";

#[cfg(target_os = "linux")]
fn has_host() -> zbus::Result<bool> {
    use zbus::blocking::{Connection, Proxy};
    let bus = Connection::session()?;
    let watcher = "org.kde.StatusNotifierWatcher";
    Proxy::new(&bus, watcher, "/StatusNotifierWatcher", watcher)?
        .get_property("IsStatusNotifierHostRegistered")
}

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    // Linux에서는 표시할 곳이 없어도 아이콘 생성은 성공한다.
    #[cfg(target_os = "linux")]
    if !has_host().unwrap_or(false) {
        return Ok(());
    }
    let show = MenuItem::with_id(app, "open", "열기", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", PAUSE, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &pause, &quit])?;
    let icon = TrayIconBuilder::with_id(ID)
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip(PRODUCT_NAME)
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_tray_icon_event(|icon, event| {
            if !cfg!(target_os = "macos")
                && matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                )
            {
                open(icon.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => open(app),
            "pause" => {
                tauri::async_runtime::spawn(toggle(app.clone()));
            }
            "quit" => {
                tauri::async_runtime::spawn(quit_local(app.clone()));
            }
            _ => {}
        })
        .build(app)?;

    let window = app.get_webview_window("main").unwrap();
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            if let Err(e) = hide(&handle) {
                eprintln!("창을 숨기지 못했습니다: {e}");
                return;
            }
            api.prevent_close();
        }
    });
    tauri::async_runtime::spawn(async move {
        if let Err(e) = monitor(icon, pause).await {
            eprintln!("트레이 표시 실패: {e}");
        }
    });
    Ok(())
}

fn hide(app: &AppHandle) -> tauri::Result<()> {
    app.get_webview_window("main").unwrap().hide()?;
    app.state::<Hidden>().send_replace(true);
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory)?;
    if std::fs::File::create_new(client::home().join("tray-notice")).is_ok() {
        let icon = if cfg!(windows) {
            "화면 오른쪽 아래의 작은 아이콘"
        } else {
            "화면 위의 아이콘"
        };
        notify(
            app,
            &format!("창을 닫아도 계속 돕니다. 끄려면 {icon} 메뉴에서 종료를 누르세요."),
        );
    }
    Ok(())
}

fn notify(app: &AppHandle, body: &str) {
    if let Err(e) = app.notification().builder().body(body).show() {
        eprintln!("알림을 보내지 못했습니다: {e}");
    }
}

pub fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(target_os = "macos")]
        if let Err(e) = app.set_activation_policy(tauri::ActivationPolicy::Regular) {
            eprintln!("Dock에 표시하지 못했습니다: {e}");
        }
        if let Err(e) = window
            .show()
            .and_then(|_| window.unminimize())
            .and_then(|_| window.set_focus())
        {
            eprintln!("창을 열지 못했습니다: {e}");
        }
        app.state::<Hidden>().send_replace(false);
        wake(app);
    }
}

async fn quit_local(app: AppHandle) {
    // 이 PC를 막 여는 중이면 연결이 끝난 뒤 종료한다.
    let connections = app.state::<Connection>();
    let _guard = connections.lock().await;
    match client::quit(&client::home()).await {
        Ok(()) => app.exit(0),
        Err(e) => eprintln!("종료 실패: {e}"),
    }
}

/// 누르면 이어서 할 상태
fn halted(overview: &Overview) -> bool {
    overview.stop.is_some() || client::resting(overview)
}

async fn toggle(app: AppHandle) {
    let local = app.state::<Connection>().lock().await.local.clone();
    if let Some(client) = local {
        let request = if halted(&client.view().overview) {
            Ask::Resume(Scope::All)
        } else {
            Ask::Pause(Scope::All)
        };
        if let Err(e) = client.ask(request).await {
            eprintln!("작업 상태 변경 실패: {e}");
        }
    }
}

async fn monitor(icon: TrayIcon, pause: MenuItem<tauri::Wry>) -> Result<(), String> {
    let home = client::home();
    let program = program()?;
    let connections = icon.app_handle().state::<Connection>();
    let mut last = PRODUCT_NAME.to_owned();
    let mut action = None;
    let mut asking = None;
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let local = {
            let mut connections = connections.lock().await;
            if connections.local.is_none() {
                // 켜지거나 꺼지는 틈이면 다음 번에 다시 본다.
                connections.local = Client::running(&home, &program).await.unwrap_or(None);
            }
            connections.local.clone()
        };
        let view = local.as_ref().map(Client::view).filter(|v| v.connected);
        let overview = view.as_ref().map(|v| &v.overview);
        // 창이 숨어 있으면 연결 요청을 알림으로 알린다. 요청마다 한 번.
        let knock = view.as_ref().and_then(|v| {
            let devices = &v.overview.settings.devices;
            v.knock
                .as_ref()
                .filter(|(id, ..)| !devices.iter().any(|d| &d.id == id))
        });
        if knock != asking.as_ref() {
            let app = icon.app_handle();
            if let Some((_, name, _)) = knock
                && *app.state::<Hidden>().borrow()
            {
                notify(
                    app,
                    &format!("{name}에서 연결을 요청했습니다. 창을 열어 숫자를 확인하세요."),
                );
            }
            asking = knock.cloned();
        }
        let next = overview.map(|o| if halted(o) { RESUME } else { PAUSE });
        if action != next {
            pause
                .set_text(next.unwrap_or(PAUSE))
                .map_err(|e| e.to_string())?;
            pause
                .set_enabled(next.is_some())
                .map_err(|e| e.to_string())?;
            action = next;
        }
        let line = tooltip(overview);
        if line != last {
            icon.set_tooltip(Some(&line)).map_err(|e| e.to_string())?;
            last = line;
        }
    }
}

fn tooltip(overview: Option<&Overview>) -> String {
    let Some(o) = overview else {
        return PRODUCT_NAME.to_owned();
    };
    let count = o.works.len();
    let status = match &o.stop {
        None if client::resting(o) => "다른 프로그램이 그래픽카드를 쓰는 동안 쉽니다".into(),
        Some(Stop::Pc(reason)) => {
            let reason: String = reason
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(48)
                .collect();
            format!("멈춤 - {reason}")
        }
        Some(Stop::User) => "일시정지".into(),
        None if o.progress.now.is_none() && o.progress.helping.is_some() => {
            let name = o.progress.helping.as_deref().unwrap_or_default();
            format!("{name}의 영상을 돕는 중")
        }
        None if count == 0 => "할 일이 없습니다".into(),
        None => match &o.progress.now {
            Some((_, kind, fraction)) => {
                let step = match kind {
                    Kind::Listen => "전사",
                    Kind::Translate => "번역",
                };
                format!("{count}편 남음, {step} 중 {}%", (fraction * 100.0).round())
            }
            None => format!("{count}편 남음"),
        },
    };
    format!("{PRODUCT_NAME}: {status}")
}
