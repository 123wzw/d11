mod p2p;
mod db;

use db::{Database, TransferHistory, TransferType};
use p2p::{P2PNetwork, FileShareEvent};
use std::sync::Arc;
use tauri::{
    CustomMenuItem, Manager, SystemTray, SystemTrayEvent, SystemTrayMenu, SystemTrayMenuItem,
};
use tokio::sync::{mpsc, RwLock};
use tracing::{info, error, warn};
use chrono::Utc;
use uuid::Uuid;

struct AppState {
    p2p_network: Arc<RwLock<Option<P2PNetwork>>>,
    event_sender: mpsc::Sender<FileShareEvent>,
    event_receiver: Arc<RwLock<Option<mpsc::Receiver<FileShareEvent>>>>,
    db: Arc<Database>,
}

#[tauri::command]
async fn start_service(state: tauri::State<'_, AppState>) -> Result<String, String> {
    info!("Starting P2P service...");

    let mut p2p_guard = state.p2p_network.write().await;
    if p2p_guard.is_some() {
        return Ok("Service already running".to_string());
    }

    let network = P2PNetwork::new().await;
    network.set_event_sender(state.event_sender.clone()).await;
    let peer_id = network.get_local_peer_id();
    *p2p_guard = Some(network);

    info!("P2P service started with peer ID: {}", peer_id);
    Ok(peer_id)
}

#[tauri::command]
async fn stop_service(state: tauri::State<'_, AppState>) -> Result<(), String> {
    info!("Stopping P2P service...");

    let mut p2p_guard = state.p2p_network.write().await;
    if let Some(network) = p2p_guard.take() {
        network.stop().await;
    }

    Ok(())
}

#[tauri::command]
async fn get_peers(state: tauri::State<'_, AppState>) -> Result<Vec<p2p::PeerInfo>, String> {
    let p2p_guard = state.p2p_network.read().await;
    if let Some(network) = p2p_guard.as_ref() {
        Ok(network.get_peers().await)
    } else {
        Ok(Vec::new())
    }
}

#[tauri::command]
async fn send_file(
    state: tauri::State<'_, AppState>,
    peer_id: String,
    file_path: String,
) -> Result<(), String> {
    let p2p_guard = state.p2p_network.read().await;
    if let Some(network) = p2p_guard.as_ref() {
        network
            .send_file(peer_id, std::path::PathBuf::from(file_path))
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err("Service not started".to_string())
    }
}

#[tauri::command]
async fn get_local_peer_id(state: tauri::State<'_, AppState>) -> Result<Option<String>, String> {
    let p2p_guard = state.p2p_network.read().await;
    Ok(p2p_guard.as_ref().map(|n| n.get_local_peer_id()))
}

#[tauri::command]
async fn get_transfer_history(state: tauri::State<'_, AppState>) -> Result<Vec<TransferHistory>, String> {
    match state.db.get_all_transfers().await {
        Ok(transfers) => Ok(transfers),
        Err(e) => {
            error!("Failed to get transfer history: {}", e);
            Err(format!("Failed to get transfer history: {}", e))
        }
    }
}

#[tauri::command]
async fn clear_transfer_history(state: tauri::State<'_, AppState>) -> Result<(), String> {
    match state.db.clear_history().await {
        Ok(_) => {
            info!("Transfer history cleared");
            Ok(())
        }
        Err(e) => {
            error!("Failed to clear transfer history: {}", e);
            Err(format!("Failed to clear transfer history: {}", e))
        }
    }
}

fn create_system_tray() -> SystemTray {
    let start = CustomMenuItem::new("start".to_string(), "启动服务");
    let stop = CustomMenuItem::new("stop".to_string(), "停止服务");
    let quit = CustomMenuItem::new("quit".to_string(), "退出");

    let tray_menu = SystemTrayMenu::new()
        .add_item(start)
        .add_item(stop)
        .add_native_item(SystemTrayMenuItem::Separator)
        .add_item(quit);

    SystemTray::new().with_menu(tray_menu)
}

fn handle_system_tray_event(app: &tauri::AppHandle, event: SystemTrayEvent) {
    match event {
        SystemTrayEvent::LeftClick { .. } => {
            let window = app.get_window("main").unwrap();
            window.show().unwrap();
            window.set_focus().unwrap();
        }
        SystemTrayEvent::MenuItemClick { id, .. } => match id.as_str() {
            "start" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    match start_service(state).await {
                        Ok(peer_id) => {
                            info!("Service started: {}", peer_id);
                        }
                        Err(e) => {
                            error!("Failed to start service: {}", e);
                        }
                    }
                });
            }
            "stop" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    let _ = stop_service(state).await;
                });
            }
            "quit" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    let _ = stop_service(state).await;
                    app_handle.exit(0);
                });
            }
            _ => {}
        },
        _ => {}
    }
}

fn main() {
    tracing_subscriber::fmt::init();

    let (event_sender, event_receiver) = mpsc::channel(32);

    let app_dir = tauri::api::path::app_data_dir(&tauri::generate_context!().config())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    std::fs::create_dir_all(&app_dir).ok();
    let db_path = app_dir.join("transfer_history.db");
    info!("Database path: {:?}", db_path);

    let db = Arc::new(Database::new(db_path).expect("Failed to initialize database"));

    let app_state = AppState {
        p2p_network: Arc::new(RwLock::new(None)),
        event_sender,
        event_receiver: Arc::new(RwLock::new(Some(event_receiver))),
        db,
    };

    let system_tray = create_system_tray();

    let db_clone = db.clone();

    tauri::Builder::default()
        .manage(app_state)
        .system_tray(system_tray)
        .on_system_tray_event(handle_system_tray_event)
        .setup(move |app| {
            let app_handle = app.handle();
            tauri::async_runtime::spawn(async move {
                let mut receiver = {
                    let state = app_handle.state::<AppState>();
                    state.event_receiver.write().await.take()
                };

                if let Some(mut rx) = receiver.take() {
                    while let Some(event) = rx.recv().await {
                        match event {
                            FileShareEvent::FileSent { peer_id, file_name, success, file_size } => {
                                let transfer = TransferHistory {
                                    id: Uuid::new_v4(),
                                    file_name,
                                    file_size,
                                    peer_id: peer_id.to_string(),
                                    transfer_type: TransferType::Send,
                                    transfer_time: Utc::now(),
                                    success,
                                };
                                if let Err(e) = db_clone.add_transfer(transfer).await {
                                    error!("Failed to record send history: {}", e);
                                }
                            }
                            FileShareEvent::FileReceived { from, file_name, save_path: _, success, file_size } => {
                                let transfer = TransferHistory {
                                    id: Uuid::new_v4(),
                                    file_name,
                                    file_size,
                                    peer_id: from.to_string(),
                                    transfer_type: TransferType::Receive,
                                    transfer_time: Utc::now(),
                                    success,
                                };
                                if let Err(e) = db_clone.add_transfer(transfer).await {
                                    error!("Failed to record receive history: {}", e);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_service,
            stop_service,
            get_peers,
            send_file,
            get_local_peer_id,
            get_transfer_history,
            clear_transfer_history
        ])
        .on_window_event(|event| match event.event() {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let window = event.window();
                if let Err(e) = window.hide() {
                    eprintln!("Failed to hide window: {}", e);
                }
                api.prevent_close();
            }
            tauri::WindowEvent::Destroyed => {
                let app_handle = event.window().app_handle();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    let _ = stop_service(state).await;
                });
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
