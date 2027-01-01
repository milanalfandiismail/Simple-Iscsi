use super::*;

pub(super) fn apply_socket_buffers(sock: &Socket) {
    let _ = sock.set_recv_buffer_size(SOCKET_BUF_SIZE);
    let _ = sock.set_send_buffer_size(SOCKET_BUF_SIZE);
}

pub(super) fn bind_transfer_socket(bind_ip: &str) -> std::io::Result<UdpSocket> {
    let addr: SocketAddr = format!("{}:0", bind_ip).parse().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    apply_socket_buffers(&sock);
    sock.set_nonblocking(true)?;
    sock.bind(&addr.into())?;
    UdpSocket::from_std(sock.into())
}

pub(super) fn is_peer_closed(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::ConnectionAborted)
}

pub(super) fn match_ack(wire: u16, last_acked: u64, last_sent: u64) -> Option<u64> {
    if last_sent < last_acked { return None; }
    for count in last_acked..=last_sent {
        if (count as u16) == wire {
            return Some(count);
        }
    }
    None
}

pub(super) fn tftp_listen_ips(config: &SharedConfig) -> Vec<String> {
    crate::netboot::bind_plan::plan_tftp_bind(&config.read()).ips
}


