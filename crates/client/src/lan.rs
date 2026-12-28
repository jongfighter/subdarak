//! 같은 망의 본체 찾기와 이 화면이 기억하는 PC 목록.
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::Duration;
use std::{fs, io};

use contract::{Device, Request};
use if_addrs::IfAddr;
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, SockRef, Socket, TcpKeepalive, Type};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::{sleep, timeout};

pub const PORT: u16 = 45831;
const QUESTION: &[u8] = b"subtitle-core?";
/// 받기가 실패한 뒤 쉬는 틈. 헛돌지 않게 한다.
const PAUSE: Duration = Duration::from_millis(10);

/// 사라진 상대를 알아채고 끊는다. 화면과 본체 양쪽의 TCP 연결에 건다.
pub fn keepalive(stream: &TcpStream) -> io::Result<()> {
    let socket = SockRef::from(stream);
    let probes = TcpKeepalive::new()
        .with_time(Duration::from_secs(5))
        .with_interval(Duration::from_secs(2));
    socket.set_tcp_keepalive(&probes)?;
    // 보낸 것이 남아 있는 동안에는 keepalive 가 돌지 않는다.
    #[cfg(target_os = "linux")]
    socket.set_tcp_user_timeout(Some(Duration::from_secs(15)))?;
    Ok(())
}

/// 주소가 다른 PC에 넘어갔으면 인사하지 않는다.
#[derive(Serialize, Deserialize)]
pub struct Greeting {
    pub target: Option<String>,
    #[serde(flatten)]
    pub request: Request,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Pc {
    pub id: String,
    pub name: String,
    pub address: String,
}

impl Pc {
    pub(super) fn moved(&self, found: Vec<Self>) -> Option<Self> {
        found
            .into_iter()
            .find(|p| p.id == self.id && p.address != self.address)
    }

    pub fn at(address: &str) -> Self {
        let address = address.trim();
        Self {
            id: String::new(),
            name: address.into(),
            address: if address.contains(':') {
                address.into()
            } else {
                format!("{address}:{PORT}")
            },
        }
    }
}

pub fn known(home: &Path) -> Result<Vec<Pc>, String> {
    let data = match fs::read(home.join("pcs.json")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("PC 목록 읽기 실패: {e}")),
        Ok(data) => data,
    };
    serde_json::from_slice(&data).map_err(|e| format!("PC 목록 오류: {e}"))
}

fn save(home: &Path, pcs: &[Pc]) -> Result<(), String> {
    fs::write(home.join("pcs.json"), serde_json::to_vec(pcs).unwrap())
        .map_err(|e| format!("PC 목록 저장 실패: {e}"))
}

pub fn remove(home: &Path, id: &str) -> Result<(), String> {
    let mut pcs = known(home)?;
    pcs.retain(|pc| pc.id != id);
    save(home, &pcs)
}

pub(super) fn remember(home: &Path, pc: &Pc) -> Result<(), String> {
    let mut pcs = known(home)?;
    if pcs.first() == Some(pc) {
        return Ok(());
    }
    pcs.retain(|old| old.id != pc.id);
    pcs.insert(0, pc.clone());
    save(home, &pcs)
}

pub async fn answer(host: Device, port: u16) -> io::Result<()> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(target_os = "macos")]
    socket.set_reuse_port(true)?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT)).into())?;
    socket.set_nonblocking(true)?;
    let socket = UdpSocket::from_std(socket.into())?;
    let answer = serde_json::to_vec(&(host, port))?;
    let mut buf = [0; 64];
    // 꾸러미 하나의 오류(Windows 의 "port unreachable" 등)는 건너뛴다.
    loop {
        match socket.recv_from(&mut buf).await {
            Ok((len, peer)) if &buf[..len] == QUESTION => {
                let _ = socket.send_to(&answer, peer).await;
            }
            Ok(_) => {}
            Err(_) => sleep(PAUSE).await,
        }
    }
}

pub async fn discover(known: &[Pc]) -> io::Result<Vec<Pc>> {
    // 방송에 대한 답이 돌아오지 않는 망에서는 마지막 주소에도 직접 묻는다.
    let direct = known.iter().filter_map(|pc| {
        let mut addr = pc.address.parse::<SocketAddr>().ok()?;
        addr.set_port(PORT);
        Some(addr)
    });
    let addresses = if_addrs::get_if_addrs()?
        .into_iter()
        .filter_map(|interface| {
            let IfAddr::V4(addr) = interface.addr else {
                return None;
            };
            addr.broadcast.map(|ip| SocketAddr::from((ip, PORT)))
        });
    query(direct.chain(addresses)).await
}

async fn query(addresses: impl Iterator<Item = SocketAddr>) -> io::Result<Vec<Pc>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
    socket.set_broadcast(true)?;
    for address in addresses {
        // 연결이 끊긴 망이 있어도 나머지에는 묻는다.
        let _ = socket.send_to(QUESTION, address).await;
    }
    let mut found = BTreeMap::new();
    let mut buf = [0; 1024];
    let receive = async {
        loop {
            let Ok((n, peer)) = socket.recv_from(&mut buf).await else {
                sleep(PAUSE).await;
                continue;
            };
            if let Ok((device, port)) = serde_json::from_slice::<(Device, u16)>(&buf[..n]) {
                found.entry(device.id.clone()).or_insert(Pc {
                    id: device.id,
                    name: device.name,
                    address: SocketAddr::new(peer.ip(), port).to_string(),
                });
            }
        }
    };
    // 시간이 다 될 때까지 받는다.
    let _ = timeout(Duration::from_millis(600), receive).await;
    Ok(found.into_values().collect())
}

#[cfg(test)]
#[tokio::test]
async fn moved_by_id() {
    let old = Pc {
        id: "a".into(),
        name: "방".into(),
        address: "127.0.0.1:3456".into(),
    };
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let reply = async {
        let mut buf = [0; 64];
        let (n, peer) = server.recv_from(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], QUESTION);
        for (id, port) in [("b", 1234), ("a", 5678)] {
            let host = Device {
                id: id.into(),
                name: old.name.clone(),
            };
            let data = serde_json::to_vec(&(host, port)).unwrap();
            server.send_to(&data, peer).await.unwrap();
        }
    };
    let (found, ()) = tokio::join!(query([address].into_iter()), reply);
    assert_eq!(old.moved(found.unwrap()).unwrap().address, "127.0.0.1:5678");
}
