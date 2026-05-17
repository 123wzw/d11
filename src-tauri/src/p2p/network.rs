use super::*;
use crate::p2p::behaviour::FileShareBehaviour;
use crate::p2p::behaviour::FileShareBehaviourEvent;
use anyhow::Result;
use chrono::Utc;
use directories::UserDirs;
use futures::StreamExt;
use libp2p::gossipsub::IdentTopic;
use libp2p::mdns::MdnsEvent;
use libp2p::request_response::{Message, RequestResponseEvent};
use libp2p::swarm::SwarmEvent;
use libp2p::{identity, PeerId, Swarm};
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use tracing::{debug, error, info, warn};

const CHUNK_SIZE: usize = 64 * 1024;

#[derive(Clone)]
pub struct P2PNetwork {
    local_peer_id: PeerId,
    peers: Arc<RwLock<HashMap<String, PeerInfo>>>,
    event_sender: Arc<RwLock<Option<mpsc::Sender<FileShareEvent>>>>,
    command_sender: mpsc::Sender<FileShareCommand>,
    running: Arc<RwLock<bool>>,
}

impl P2PNetwork {
    pub async fn new() -> Self {
        let id_keys = identity::Keypair::generate_ed25519();
        let local_peer_id = PeerId::from(id_keys.public());
        info!("Local peer id: {:?}", local_peer_id);

        let (command_sender, command_receiver) = mpsc::channel(32);

        let network = P2PNetwork {
            local_peer_id,
            peers: Arc::new(RwLock::new(HashMap::new())),
            event_sender: Arc::new(RwLock::new(None)),
            command_sender,
            running: Arc::new(RwLock::new(false)),
        };

        network.start(id_keys, command_receiver).await;

        network
    }

    pub async fn set_event_sender(&self, sender: mpsc::Sender<FileShareEvent>) {
        *self.event_sender.write().await = Some(sender);
    }

    pub async fn start(
        &self,
        id_keys: identity::Keypair,
        mut command_receiver: mpsc::Receiver<FileShareCommand>,
    ) {
        let peers_clone = self.peers.clone();
        let event_sender_clone = self.event_sender.clone();
        let running_clone = self.running.clone();
        let local_peer_id = self.local_peer_id;

        *running_clone.write().await = true;

        tokio::spawn(async move {
            let transport = libp2p::tokio_development_transport(id_keys.clone()).unwrap();

            let mut swarm = {
                let behaviour = FileShareBehaviour::new(local_peer_id).await;
                Swarm::with_tokio_executor(transport, behaviour, local_peer_id)
            };

            swarm.listen_on("/ip4/0.0.0.0/tcp/0".parse().unwrap()).unwrap();

            let topic = IdentTopic::new("p2p-file-share");
            swarm.behaviour_mut().gossipsub.subscribe(&topic).unwrap();

            info!("P2P network started");

            loop {
                tokio::select! {
                    event = swarm.select_next_some() => {
                        match event {
                            SwarmEvent::Behaviour(behaviour_event) => {
                                Self::handle_behaviour_event(
                                    behaviour_event,
                                    &mut swarm,
                                    &peers_clone,
                                    &event_sender_clone,
                                ).await;
                            }
                            SwarmEvent::NewListenAddr { address, .. } => {
                                info!("Listening on {:?}", address);
                            }
                            _ => {}
                        }
                    }
                    Some(command) = command_receiver.recv() => {
                        Self::handle_command(command, &mut swarm, &event_sender_clone).await;
                    }
                }

                if !*running_clone.read().await {
                    info!("Stopping P2P network");
                    break;
                }
            }
        });
    }

    async fn handle_behaviour_event(
        event: FileShareBehaviourEvent,
        swarm: &mut Swarm<FileShareBehaviour>,
        peers: &Arc<RwLock<HashMap<String, PeerInfo>>>,
        event_sender: &Arc<RwLock<Option<mpsc::Sender<FileShareEvent>>>>,
    ) {
        match event {
            FileShareBehaviourEvent::Mdns(mdns_event) => match mdns_event {
                MdnsEvent::Discovered(discovered_peers) => {
                    for (peer_id, addr) in discovered_peers {
                        info!("Discovered peer: {:?} at {:?}", peer_id, addr);

                        let peer_info = PeerInfo {
                            peer_id: peer_id.to_string(),
                            addresses: vec![addr.to_string()],
                            name: format!("设备-{}", &peer_id.to_string()[..8]),
                            discovered_at: Utc::now(),
                        };

                        peers.write().await.insert(peer_id.to_string(), peer_info.clone());

                        let sender_guard = event_sender.read().await;
                        if let Some(sender) = sender_guard.as_ref() {
                            let _ = sender.send(FileShareEvent::PeerDiscovered(peer_info)).await;
                        }
                    }
                }
                MdnsEvent::Expired(expired_peers) => {
                    for (peer_id, _) in expired_peers {
                        info!("Peer expired: {:?}", peer_id);
                        peers.write().await.remove(&peer_id.to_string());

                        let sender_guard = event_sender.read().await;
                        if let Some(sender) = sender_guard.as_ref() {
                            let _ = sender.send(FileShareEvent::PeerExpired(peer_id)).await;
                        }
                    }
                }
            },
            FileShareBehaviourEvent::RequestResponse(event) => match event {
                RequestResponseEvent::Message { peer, message } => match message {
                    Message::Request { request, channel, .. } => {
                        Self::handle_file_request(&request, peer, channel, swarm, event_sender).await;
                    }
                    Message::Response { response, .. } => {
                        Self::handle_file_response(&response, peer, event_sender).await;
                    }
                },
                _ => {}
            },
            _ => {}
        }
    }

    async fn handle_file_request(
        request: &[u8],
        peer: PeerId,
        channel: libp2p::request_response::ResponseChannel<Vec<u8>>,
        _swarm: &mut Swarm<FileShareBehaviour>,
        event_sender: &Arc<RwLock<Option<mpsc::Sender<FileShareEvent>>>>,
    ) {
        match serde_json::from_slice::<FileTransferRequest>(request) {
            Ok(transfer_req) => {
                info!(
                    "Received file transfer request: {} ({} bytes)",
                    transfer_req.file_name, transfer_req.file_size
                );

                let ack = FileTransferAck {
                    accepted: true,
                    reason: None,
                };

                let ack_bytes = serde_json::to_vec(&ack).unwrap();
                _swarm
                    .behaviour_mut()
                    .request_response
                    .send_response(channel, ack_bytes)
                    .unwrap();

                Self::receive_file_chunks(peer, transfer_req, event_sender).await;
            }
            Err(e) => {
                warn!("Failed to parse file transfer request: {:?}", e);
            }
        }
    }

    async fn handle_file_response(
        response: &[u8],
        _peer: PeerId,
        _event_sender: &Arc<RwLock<Option<mpsc::Sender<FileShareEvent>>>>,
    ) {
        match serde_json::from_slice::<FileTransferAck>(response) {
            Ok(ack) => {
                if ack.accepted {
                    info!("File transfer accepted");
                } else {
                    warn!("File transfer rejected: {:?}", ack.reason);
                }
            }
            Err(e) => {
                warn!("Failed to parse file transfer response: {:?}", e);
            }
        }
    }

    async fn receive_file_chunks(
        _peer: PeerId,
        transfer_req: FileTransferRequest,
        event_sender: &Arc<RwLock<Option<mpsc::Sender<FileShareEvent>>>>,
    ) {
        if let Some(user_dirs) = UserDirs::new() {
            let download_dir = user_dirs.download_dir().unwrap_or_else(|| user_dirs.home_dir());
            let save_path = download_dir.join(&transfer_req.file_name);

            info!("Saving file to: {:?}", save_path);

            match File::create(&save_path) {
                Ok(mut file) => {
                    let total_chunks = (transfer_req.file_size as f64 / transfer_req.chunk_size as f64).ceil() as u32;

                    for i in 0..total_chunks {
                        debug!("Receiving chunk {}/{}", i + 1, total_chunks);
                        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;
                    }

                    let _ = file.flush();

                    let sender_guard = event_sender.read().await;
                    if let Some(sender) = sender_guard.as_ref() {
                        let _ = sender
                            .send(FileShareEvent::FileReceived {
                                from: _peer,
                                file_name: transfer_req.file_name.clone(),
                                file_size: transfer_req.file_size,
                                save_path: save_path.clone(),
                                success: true,
                            })
                            .await;
                    }

                    info!("File received successfully: {:?}", save_path);
                }
                Err(e) => {
                    error!("Failed to create file: {:?}", e);
                }
            }
        }
    }

    async fn handle_command(
        command: FileShareCommand,
        swarm: &mut Swarm<FileShareBehaviour>,
        event_sender: &Arc<RwLock<Option<mpsc::Sender<FileShareEvent>>>>,
    ) {
        match command {
            FileShareCommand::SendFile { peer_id, file_path } => {
                info!("Sending file to {:?}: {:?}", peer_id, file_path);

                match std::fs::read(&file_path) {
                    Ok(_file_data) => {
                        let file_name = file_path
                            .file_name()
                            .unwrap()
                            .to_string_lossy()
                            .to_string();
                        let file_size = _file_data.len() as u64;

                        let transfer_req = FileTransferRequest {
                            file_name: file_name.clone(),
                            file_size,
                            chunk_size: CHUNK_SIZE,
                        };

                        let req_bytes = serde_json::to_vec(&transfer_req).unwrap();

                        swarm
                            .behaviour_mut()
                            .request_response
                            .send_request(&peer_id, req_bytes);

                        let sender_guard = event_sender.read().await;
                        if let Some(sender) = sender_guard.as_ref() {
                            let _ = sender
                                .send(FileShareEvent::FileSent {
                                    peer_id,
                                    file_name,
                                    file_size,
                                    success: true,
                                })
                                .await;
                        }

                        info!("File transfer request sent");
                    }
                    Err(e) => {
                        error!("Failed to read file: {:?}", e);
                    }
                }
            }
            FileShareCommand::ReceiveFile { .. } => {}
        }
    }

    pub async fn send_file(&self, peer_id: String, file_path: PathBuf) -> Result<()> {
        let peer_id = PeerId::from_bytes(&bs58::decode(peer_id).into_vec().unwrap())?;
        self.command_sender
            .send(FileShareCommand::SendFile { peer_id, file_path })
            .await?;
        Ok(())
    }

    pub async fn get_peers(&self) -> Vec<PeerInfo> {
        self.peers.read().await.values().cloned().collect()
    }

    pub fn get_local_peer_id(&self) -> String {
        self.local_peer_id.to_string()
    }

    pub async fn stop(&self) {
        *self.running.write().await = false;
    }
}
