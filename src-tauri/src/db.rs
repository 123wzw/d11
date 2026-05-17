use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, Result};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum TransferType {
    Send,
    Receive,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TransferHistory {
    pub id: Uuid,
    pub file_name: String,
    pub file_size: u64,
    pub peer_id: String,
    pub transfer_type: TransferType,
    pub transfer_time: DateTime<Utc>,
    pub success: bool,
}

pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn new(path: PathBuf) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init_schema(&conn)?;
        Ok(Database {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS transfer_history (
                id TEXT PRIMARY KEY,
                file_name TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                peer_id TEXT NOT NULL,
                transfer_type TEXT NOT NULL,
                transfer_time TEXT NOT NULL,
                success INTEGER NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_transfer_time ON transfer_history (transfer_time DESC)",
            [],
        )?;

        Ok(())
    }

    pub async fn add_transfer(&self, transfer: TransferHistory) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO transfer_history (
                id, file_name, file_size, peer_id, transfer_type, transfer_time, success
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                transfer.id.to_string(),
                transfer.file_name,
                transfer.file_size as i64,
                transfer.peer_id,
                match transfer.transfer_type {
                    TransferType::Send => "send",
                    TransferType::Receive => "receive",
                },
                transfer.transfer_time.to_rfc3339(),
                transfer.success as i32,
            ],
        )?;
        Ok(())
    }

    pub async fn get_all_transfers(&self) -> Result<Vec<TransferHistory>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, file_name, file_size, peer_id, transfer_type, transfer_time, success
             FROM transfer_history ORDER BY transfer_time DESC",
        )?;

        let transfer_iter = stmt.query_map([], |row| {
            let id_str: String = row.get(0)?;
            let transfer_type_str: String = row.get(4)?;
            let time_str: String = row.get(5)?;

            Ok(TransferHistory {
                id: Uuid::parse_str(&id_str).unwrap_or(Uuid::new_v4()),
                file_name: row.get(1)?,
                file_size: row.get::<_, i64>(2)? as u64,
                peer_id: row.get(3)?,
                transfer_type: if transfer_type_str == "send" {
                    TransferType::Send
                } else {
                    TransferType::Receive
                },
                transfer_time: DateTime::parse_from_rfc3339(&time_str)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                success: row.get::<_, i32>(6)? != 0,
            })
        })?;

        let mut transfers = Vec::new();
        for transfer in transfer_iter {
            transfers.push(transfer?);
        }

        Ok(transfers)
    }

    pub async fn clear_history(&self) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute("DELETE FROM transfer_history", [])?;
        Ok(())
    }
}
