pub struct FileShareProtocol;

impl libp2p::core::ProtocolName for FileShareProtocol {
    fn protocol_name(&self) -> &[u8] {
        b"/p2p-file-share/1.0.0"
    }
}
