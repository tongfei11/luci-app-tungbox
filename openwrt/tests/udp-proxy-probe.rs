//! VM probe: SOCKS5 UDP ASSOCIATE + STUN binding over the configured proxy.
//! Usage: udp-proxy-probe PROXY_IP:PORT STUN_IPV4:PORT
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--direct") {
        let target: SocketAddr = args.get(2).ok_or("missing STUN address")?.parse()?;
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.set_read_timeout(Some(Duration::from_secs(8)))?;
        let transaction = *b"tungbox-0331";
        let mut packet = vec![0, 1, 0, 0, 0x21, 0x12, 0xa4, 0x42];
        packet.extend_from_slice(&transaction);
        socket.send_to(&packet, target)?;
        let mut response = [0; 2048];
        let (length, source) = socket.recv_from(&mut response)?;
        if source != target || length < 20 || response[..2] != [1, 1]
            || response[4..8] != [0x21, 0x12, 0xa4, 0x42]
            || response[8..20] != transaction {
            return Err("invalid transparent STUN response".into());
        }
        println!("PASS: transparent UDP returned a matching STUN binding response");
        return Ok(());
    }
    let proxy: SocketAddr = args.get(1).ok_or("missing proxy")?.parse()?;
    let target: SocketAddr = args.get(2).ok_or("missing STUN address")?.parse()?;
    let std::net::IpAddr::V4(dest) = target.ip() else { return Err("STUN target must be IPv4".into()); };
    let udp=UdpSocket::bind("0.0.0.0:0")?;
    udp.set_read_timeout(Some(Duration::from_secs(8)))?;
    let mut tcp=TcpStream::connect_timeout(&proxy,Duration::from_secs(5))?;
    tcp.set_read_timeout(Some(Duration::from_secs(5)))?;
    tcp.write_all(&[5,1,0])?;
    let mut hello=[0;2]; tcp.read_exact(&mut hello)?;
    if hello != [5,0] { return Err("SOCKS authentication required or rejected".into()); }
    let mut associate=vec![5,3,0,1,0,0,0,0];
    associate.extend_from_slice(&udp.local_addr()?.port().to_be_bytes());
    tcp.write_all(&associate)?;
    let mut response=[0;4];tcp.read_exact(&mut response)?;
    if response[0]!=5 || response[1]!=0 { return Err("UDP associate failed".into()); }
    let relay_ip=match response[3] {
        1=>{let mut ip=[0;4];tcp.read_exact(&mut ip)?;std::net::IpAddr::V4(ip.into())},
        4=>{let mut ip=[0;16];tcp.read_exact(&mut ip)?;std::net::IpAddr::V6(ip.into())},
        _=>return Err("unsupported SOCKS relay address".into()),
    };
    let mut port=[0;2];tcp.read_exact(&mut port)?;
    let relay=SocketAddr::new(if relay_ip.is_unspecified(){proxy.ip()}else{relay_ip},u16::from_be_bytes(port));
    let transaction=*b"tungbox-0329";
    let mut packet=vec![0,0,0,1]; packet.extend_from_slice(&dest.octets());packet.extend_from_slice(&target.port().to_be_bytes());
    packet.extend_from_slice(&[0,1,0,0,0x21,0x12,0xa4,0x42]);packet.extend_from_slice(&transaction);
    udp.send_to(&packet,relay)?;
    let mut buf=[0;2048];let (len,from)=udp.recv_from(&mut buf)?;
    if from!=relay || len<4 || buf[..3]!=[0,0,0] { return Err("invalid SOCKS datagram".into()); }
    let offset=match buf[3] {1=>10,4=>22,3=>7+buf[4] as usize,_=>return Err("invalid datagram address type".into())};
    if len<offset+20 || buf[offset..offset+2]!=[1,1] || buf[offset+4..offset+8]!=[0x21,0x12,0xa4,0x42] || buf[offset+8..offset+20]!=transaction {return Err("invalid STUN response".into());}
    println!("PASS: SOCKS5 UDP relay returned a matching STUN binding response");
    Ok(())
}
