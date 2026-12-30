//! 창을 숨겨도 자막은 계속 만든다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod tray;
mod update;

use std::{env, path::Path, sync::Arc, time::Duration};

use client::contract::{Answer, Ask};
use client::lan::{self, Pc};
use client::{Client, View};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, watch};

#[derive(Clone, Serialize)]
struct Screen {
    revision: u32,
    view: Arc<View>,
}

struct Active {
    revision: u32,
    client: Client,
    updates: tokio::task::JoinHandle<()>,
}

#[derive(Default)]
struct Connections {
    active: Option<Active>,
    local: Option<Client>,
}

type Connection = Mutex<Connections>;
type Hidden = watch::Sender<bool>;

/// 이 PC의 것을 켜고 붙는다. 이미 붙어 있으면 그것을 쓴다.
async fn local(connections: &mut Connections) -> Result<Client, String> {
    if let Some(client) = &connections.local
        && client.view().connected
    {
        return Ok(client.clone());
    }
    let client = Client::connect(&client::home(), &program()?).await?;
    connections.local = Some(client.clone());
    Ok(client)
}

/// 창을 열면 다른 PC를 보고 있어도 이 PC의 것은 켠다.
fn wake(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let connection = app.state::<Connection>();
        if let Err(e) = local(&mut *connection.lock().await).await {
            eprintln!("이 PC에서 켜지 못했습니다: {e}");
        }
    });
}

/// 덮어 깐 뒤에 다시 켜면 숨어 있던 옛 창이 받는다. 판이 바뀌었으면 새 것으로 다시 켠다.
/// Windows 는 설치 파일이 창을 닫고, macOS 는 끄기 전에 바꾸지 못하게 한다.
#[cfg(target_os = "linux")]
async fn reopen(app: AppHandle) {
    if update::replaced().await {
        app.restart();
    }
    tray::open(&app);
}

fn program() -> Result<std::path::PathBuf, String> {
    env::current_exe()
        .map(|path| path.with_file_name(client::program_name()))
        .map_err(|e| format!("실행 위치를 찾지 못했습니다: {e}"))
}

async fn updates(mut client: Client, app: AppHandle, revision: u32) {
    let mut hidden = app.state::<Hidden>().subscribe();
    loop {
        // 숨긴 동안 쌓인 변화는 다시 열 때 한 번만 보낸다.
        let _ = hidden.wait_for(|hidden| !hidden).await;
        let screen = Screen {
            revision,
            view: client.view(),
        };
        if let Err(e) = app.emit("view", screen) {
            eprintln!("화면에 알리지 못했습니다: {e}");
            break;
        }
        client.changed().await;
    }
}

#[tauri::command]
fn known() -> Result<Vec<Pc>, String> {
    lan::known(&client::home())
}

#[tauri::command]
fn remove(id: String) -> Result<(), String> {
    lan::remove(&client::home(), &id)
}

#[tauri::command]
async fn discover(hidden: State<'_, Hidden>) -> Result<Vec<Pc>, String> {
    let _ = hidden.subscribe().wait_for(|hidden| !hidden).await;
    let this = client::identity(&client::home())?;
    let saved = known()?;
    let mut found = lan::discover(&saved)
        .await
        .map_err(|e| format!("PC 찾기 실패: {e}"))?;
    found.retain(|pc| pc.id != this.id);
    // 방송이 닿지 않아 직접 주소를 적은 곳도 표시한다.
    let mut probes = tokio::task::JoinSet::new();
    for pc in saved {
        if !found.iter().any(|p| p.id == pc.id) {
            probes.spawn(async move {
                let connect = tokio::net::TcpStream::connect(&pc.address);
                tokio::time::timeout(Duration::from_secs(1), connect)
                    .await
                    .ok()?
                    .ok()
                    .map(|_| pc)
            });
        }
    }
    while let Some(result) = probes.join_next().await {
        if let Ok(Some(pc)) = result {
            found.push(pc);
        }
    }
    Ok(found)
}

#[tauri::command]
async fn select_pc(
    app: AppHandle,
    connection: State<'_, Connection>,
    revision: u32,
    pc: Option<Pc>,
) -> Result<(), String> {
    let mut connections = connection.lock().await;
    if let Some(old) = connections.active.take() {
        old.updates.abort();
    }
    let home = client::home();
    let client = match pc {
        Some(pc) => {
            let pc = if pc.id.is_empty() {
                Pc::at(&pc.address)
            } else {
                pc
            };
            Client::remote(&home, pc)?
        }
        None => local(&mut connections).await?,
    };
    let updates = tokio::spawn(updates(client.clone(), app, revision));
    connections.active = Some(Active {
        revision,
        client,
        updates,
    });
    Ok(())
}

#[tauri::command]
async fn ask(
    request: Ask,
    revision: u32,
    connection: State<'_, Connection>,
) -> Result<Answer, String> {
    let client = connection
        .lock()
        .await
        .active
        .as_ref()
        .filter(|active| active.revision == revision)
        .ok_or("PC에 먼저 연결하세요")?
        .client
        .clone();
    client.ask(request).await
}

/// 폴더를 열고 그 파일을 골라 둔다. 잠든 디스크를 기다리는 동안 창이 멈추지 않는다.
#[tauri::command(async)]
fn reveal(folder: String, file: String) -> Result<(), String> {
    let path = Path::new(&folder).join(file);
    if !path.exists() {
        return Err(format!("파일이 없습니다: {}", path.display()));
    }
    tauri_plugin_opener::reveal_item_in_dir(path)
        .map_err(|e| format!("폴더를 열지 못했습니다: {e}"))
}

/// 라이선스 글의 주소를 브라우저로 연다.
#[tauri::command(async)]
fn open_page(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("https 주소만 엽니다".into());
    }
    tauri_plugin_opener::open_url(url, None::<&str>)
        .map_err(|e| format!("주소를 열지 못했습니다: {e}"))
}

#[tauri::command]
fn has_tray(app: AppHandle) -> bool {
    app.tray_by_id(tray::ID).is_some()
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            #[cfg(not(target_os = "linux"))]
            tray::open(app);
            #[cfg(target_os = "linux")]
            tauri::async_runtime::spawn(reopen(app.clone()));
        }))
        .plugin(tauri_plugin_notification::init())
        .manage(Connection::default())
        .manage(Hidden::new(false))
        .setup(|app| {
            if let Err(e) = tray::install(app.handle()) {
                eprintln!("트레이를 만들지 못했습니다: {e}");
            }
            wake(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ask,
            select_pc,
            known,
            remove,
            discover,
            has_tray,
            reveal,
            open_page,
            update::newer,
            update::update
        ])
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("창을 열지 못했습니다: {e}");
            std::process::exit(1);
        });
    app.run(|_app, _event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            tray::open(_app);
        }
    });
}
