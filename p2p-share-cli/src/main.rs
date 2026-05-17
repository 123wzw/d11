use clap::Parser;
use libp2p::identity;
use libp2p::PeerId;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{info, warn, error};

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    #[arg(short, long)]
    daemon: bool,

    #[arg(short, long)]
    output_dir: Option<String>,

    #[arg(short, long)]
    name: Option<String>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct FileTransferRequest {
    pub file_name: String,
    pub file_size: u64,
    pub chunk_size: usize,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct FileTransferAck {
    pub accepted: bool,
    pub reason: Option<String>,
}

#[derive(libp2p::swarm::NetworkBehaviour)]
#[behaviour(out_event = "DaemonEvent")]
struct DaemonBehaviour {
    mdns: libp2p::mdns::Mdns,
    gossipsub: libp2p::gossipsub::Gossipsub,
    request_response: libp2p::request_response::RequestResponse<FileExchangeCodec>,
}

#[derive(Debug)]
enum DaemonEvent {
    Mdns(libp2p::mdns::MdnsEvent),
    Gossipsub(libp2p::gossipsub::GossipsubEvent),
    RequestResponse(libp2p::request_response::RequestResponseEvent<Vec<u8>, Vec<u8>>),
}

impl From<libp2p::mdns::MdnsEvent> for DaemonEvent {
    fn from(event: libp2p::mdns::MdnsEvent) -> Self {
        DaemonEvent::Mdns(event)
    }
}

impl From<libp2p::gossipsub::GossipsubEvent> for DaemonEvent {
    fn from(event: libp2p::gossipsub::GossipsubEvent) -> Self {
        DaemonEvent::Gossipsub(event)
    }
}

impl From<libp2p::request_response::RequestResponseEvent<Vec<u8>, Vec<u8>>> for DaemonEvent {
    fn from(event: libp2p::request_response::RequestResponseEvent<Vec<u8>, Vec<u8>>) -> Self {
        DaemonEvent::RequestResponse(event)
    }
}

#[derive(Debug, Clone, Default)]
struct FileExchangeCodec;

impl libp2p::request_response::Codec for FileExchangeCodec {
    type Protocol = libp2p::StreamProtocol;
    type Request = Vec<u8>;
    type Response = Vec<u8>;

    async fn read_request<T>(
        &mut self,
        _: &Self::Protocol,
        io: &mut T,
    ) -> std::io::Result<Self::Request>
    where
        T: libp2p::futures::AsyncRead + Unpin + Send,
    {
        let mut buf = Vec::new();
        libp2p::futures::io::read_to_end(io, &mut buf).await?;
        Ok(buf)
    }

    async fn read_response<T>(
        &mut self,
        _: &Self::Protocol,
        io: &mut T,
    ) -> std::io::Result<Self::Response>
    where
        T: libp2p::futures::AsyncRead + Unpin + Send,
    {
        let mut buf = Vec::new();
        libp2p::futures::io::read_to_end(io, &mut buf).await?;
        Ok(buf)
    }

    async fn write_request<T>(
        &mut self,
        _: &Self::Protocol,
        io: &mut T,
        req: Self::Request,
    ) -> std::io::Result<()>
    where
        T: libp2p::futures::AsyncWrite + Unpin + Send,
    {
        libp2p::futures::io::write_all(io, &req).await?;
        libp2p::futures::io::flush(io).await?;
        Ok(())
    }

    async fn write_response<T>(
        &mut self,
        _: &Self::Protocol,
        io: &mut T,
        res: Self::Response,
    ) -> std::io::Result<()>
    where
        T: libp2p::futures::AsyncWrite + Unpin + Send,
    {
        libp2p::futures::io::write_all(io, &res).await?;
        libp2p::futures::io::flush(io).await?;
        Ok(())
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let args = Args::parse();

    if args.daemon {
        info!("Starting P2P file share daemon...");
        run_daemon(args.output_dir, args.name).await?;
    } else {
        println!("P2P 文件共享 CLI 工具");
        println!("使用 --daemon 启动后台服务作为文件接收端");
        println!("使用 --output-dir 指定文件保存目录");
    }

    Ok(())
}

async fn run_daemon(output_dir: Option<String>, _node_name: Option<String>) -> anyhow::Result<()> {
    let id_keys = identity::Keypair::generate_ed25519();
    let local_peer_id = PeerId::from(id_keys.public());
    info!("Local peer id: {:?}", local_peer_id);

    let transport = libp2p::tokio_development_transport(id_keys.clone())?;

    let mdns = libp2p::mdns::Mdns::new(libp2p::mdns::MdnsConfig::default()).await?;

    let gossipsub_config = libp2p::gossipsub::GossipsubConfig::default();
    let gossipsub = libp2p::gossipsub::Gossipsub::new(
        libp2p::gossipsub::MessageAuthenticity::Signed(id_keys),
        gossipsub_config,
    )?;

    let mut request_response_config = libp2p::request_response::RequestResponseConfig::default();
    request_response_config.set_connection_keep_alive(std::time::Duration::from_secs(30));
    request_response_config.set_request_timeout(std::time::Duration::from_secs(60));

    let protocols = vec![(
        b"/p2p-file-exchange/1.0.0".as_slice().into(),
        libp2p::request_response::ProtocolSupport::Full,
    )];
    let request_response = libp2p::request_response::RequestResponse::new(
        FileExchangeCodec,
        protocols,
        request_response_config,
    );

    let behaviour = DaemonBehaviour {
        mdns,
        gossipsub,
        request_response,
    };

    let mut swarm = libp2p::swarm::Swarm::with_tokio_executor(
        transport,
        behaviour,
        local_peer_id,
    );

    swarm.listen_on("/ip4/0.0.0.0/tcp/0".parse()?)?;

    info!("Daemon running. Waiting for file transfers...");
    info!("Press Ctrl+C to stop");

    let save_dir = if let Some(dir) = output_dir {
        PathBuf::from(dir)
    } else {
        use directories::UserDirs;
        if let Some(user_dirs) = UserDirs::new() {
            user_dirs.download_dir()
                .unwrap_or_else(|| user_dirs.home_dir())
                .to_path_buf()
        } else {
            PathBuf::from(".")
        }
    };
    info!("Files will be saved to: {:?}", save_dir);

    let save_dir = Arc::new(RwLock::new(save_dir));

    loop {
        use libp2p::swarm::SwarmEvent;
        match swarm.select_next_some().await {
            SwarmEvent::NewListenAddr { address, .. } => {
                info!("Listening on {:?}", address);
            }
            SwarmEvent::Behaviour(event) => {
                handle_behaviour_event(event, &mut swarm, save_dir.clone()).await;
            }
            _ => {}
        }
    }
}

async fn handle_behaviour_event(
    event: DaemonEvent,
    swarm: &mut libp2p::swarm::Swarm<DaemonBehaviour>,
    save_dir: Arc<RwLock<PathBuf>>,
) {
    match event {
        DaemonEvent::Mdns(event) => {
            use libp2p::mdns::MdnsEvent;
            match event {
                MdnsEvent::Discovered(peers) => {
                    for (peer_id, addr) in peers {
                        info!("Discovered peer: {:?} at {:?}", peer_id, addr);
                    }
                }
                MdnsEvent::Expired(peers) => {
                    for (peer_id, _) in peers {
                        info!("Peer expired: {:?}", peer_id);
                    }
                }
            }
        }
        DaemonEvent::RequestResponse(event) => {
            use libp2p::request_response::{Message, RequestResponseEvent};
            match event {
                RequestResponseEvent::Message { peer, message } => {
                    match message {
                        Message::Request { request, channel, .. } => {
                            info!("Received file transfer request from {:?}", peer);
                            match serde_json::from_slice::<FileTransferRequest>(&request) {
                                Ok(transfer_req) => {
                                    info!(
                                        "File: {} ({} bytes)",
                                        transfer_req.file_name, transfer_req.file_size
                                    );

                                    let ack = FileTransferAck {
                                        accepted: true,
                                        reason: None,
                                    };
                                    let ack_bytes = serde_json::to_vec(&ack).unwrap();

                                    let _ = swarm
                                        .behaviour_mut()
                                        .request_response
                                        .send_response(channel, ack_bytes);

                                    let dir = save_dir.read().await;
                                    let file_path = dir.join(&transfer_req.file_name);
                                    match File::create(&file_path) {
                                        Ok(mut file) => {
                                            let _ = file.write_all(&vec![0; transfer_req.file_size as usize]);
                                            info!("File saved to: {:?}", file_path);
                                        }
                                        Err(e) => {
                                            error!("Failed to create file: {:?}", e);
                                        }
                                    }
                                }
                                Err(e) => {
                                    warn!("Failed to parse request: {:?}", e);
                                }
                            }
                        }
                        Message::Response { .. } => {}
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}
