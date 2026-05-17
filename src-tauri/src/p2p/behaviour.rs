use libp2p::{
    gossipsub::{Gossipsub, GossipsubConfig, GossipsubEvent, MessageAuthenticity},
    mdns::{Mdns, MdnsConfig, MdnsEvent},
    request_response::{
        ProtocolSupport, RequestResponse, RequestResponseConfig, RequestResponseEvent,
    },
    swarm::NetworkBehaviour,
    PeerId,
};
use std::time::Duration;

#[derive(NetworkBehaviour)]
#[behaviour(out_event = "FileShareBehaviourEvent")]
pub struct FileShareBehaviour {
    pub mdns: Mdns,
    pub gossipsub: Gossipsub,
    pub request_response: RequestResponse<FileExchangeCodec>,
}

#[derive(Debug)]
pub enum FileShareBehaviourEvent {
    Mdns(MdnsEvent),
    Gossipsub(GossipsubEvent),
    RequestResponse(RequestResponseEvent<Vec<u8>, Vec<u8>>),
}

impl From<MdnsEvent> for FileShareBehaviourEvent {
    fn from(event: MdnsEvent) -> Self {
        FileShareBehaviourEvent::Mdns(event)
    }
}

impl From<GossipsubEvent> for FileShareBehaviourEvent {
    fn from(event: GossipsubEvent) -> Self {
        FileShareBehaviourEvent::Gossipsub(event)
    }
}

impl From<RequestResponseEvent<Vec<u8>, Vec<u8>>> for FileShareBehaviourEvent {
    fn from(event: RequestResponseEvent<Vec<u8>, Vec<u8>>) -> Self {
        FileShareBehaviourEvent::RequestResponse(event)
    }
}

impl FileShareBehaviour {
    pub async fn new(peer_id: PeerId) -> Self {
        let mdns = Mdns::new(MdnsConfig::default())
            .await
            .expect("Failed to create mDNS");

        let gossipsub_config = GossipsubConfig::default();
        let gossipsub =
            Gossipsub::new(MessageAuthenticity::Signed(peer_id), gossipsub_config)
                .expect("Failed to create gossipsub");

        let mut request_response_config = RequestResponseConfig::default();
        request_response_config.set_connection_keep_alive(Duration::from_secs(30));
        request_response_config.set_request_timeout(Duration::from_secs(60));

        let protocols = vec![(
            b"/p2p-file-exchange/1.0.0".as_slice().into(),
            ProtocolSupport::Full,
        )];
        let request_response =
            RequestResponse::new(FileExchangeCodec, protocols, request_response_config);

        FileShareBehaviour {
            mdns,
            gossipsub,
            request_response,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FileExchangeCodec;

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
