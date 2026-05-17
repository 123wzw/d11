use libp2p::PeerId;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;
use chrono::DateTime;
use chrono::Utc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileInfo {
    pub id: Uuid,
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerInfo {
    pub peer_id: String,
    pub addresses: Vec<String>,
    pub name: String,
    pub discovered_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum FileShareCommand {
    SendFile {
        peer_id: PeerId,
        file_path: PathBuf,
    },
    ReceiveFile {
        from: PeerId,
        file_name: String,
        file_size: u64,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum FileShareEvent {
    FileSent {
        peer_id: PeerId,
        file_name: String,
        file_size: u64,
        success: bool,
    },
    FileReceived {
        from: PeerId,
        file_name: String,
        file_size: u64,
        save_path: PathBuf,
        success: bool,
    },
    PeerDiscovered(PeerInfo),
    PeerExpired(PeerId),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTransferRequest {
    pub file_name: String,
    pub file_size: u64,
    pub chunk_size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChunk {
    pub index: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTransferAck {
    pub accepted: bool,
    pub reason: Option<String>,
}
