//! The networks this PC is on: its addresses there, and what Windows calls them.

use std::net::Ipv4Addr;

use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR, WIN32_ERROR};
use windows::Win32::NetworkManagement::{IpHelper as ip, Ndis as ndis};
use windows::Win32::Networking::NetworkListManager::{
    INetworkConnection, INetworkListManager, NetworkListManager,
};
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::GUID;

/// A network this PC is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Windows' name for it: a Wi-Fi network's own, unless someone renamed it.
    pub name: Option<String>,
    pub wifi: bool,
    /// The link's speed, bits a second.
    pub speed: Option<u64>,
}

/// One address of a network adapter that's up.
struct Adapter {
    address: Ipv4Addr,
    /// It leads nowhere else: no gateway.
    dead_end: bool,
    metric: u32,
    wifi: bool,
    speed: Option<u64>,
    id: Option<GUID>,
}

/// The PC's own addresses on the networks it's on, the one it reaches others through
/// first.
pub fn local_addresses() -> Vec<Ipv4Addr> {
    let mut found = adapters();
    found.retain(|a| {
        !a.address.is_loopback() && !a.address.is_link_local() && !a.address.is_unspecified()
    });
    found.sort_by_key(|a| (a.dead_end, a.metric, a.address));
    found.into_iter().map(|a| a.address).collect()
}

/// The network the PC has the address `at` on.
///
/// The name is the Network List Manager's: asking the Wi-Fi service for it needs the
/// person's leave to know where the PC is. It can take a moment: not for the UI's thread.
pub fn at(at: Ipv4Addr) -> Option<Network> {
    if at.is_loopback() {
        return None;
    }
    let adapter = adapters().into_iter().find(|a| a.address == at)?;
    Some(Network {
        name: adapter.id.and_then(|id| match name(id) {
            Ok(name) => name,
            Err(e) => {
                tracing::debug!(error = %e, "network: no name");
                None
            }
        }),
        wifi: adapter.wifi,
        speed: adapter.speed,
    })
}

/// COM on this thread for as long as it lives.
struct Com(std::marker::PhantomData<*const ()>);

impl Com {
    fn enter() -> windows::core::Result<Self> {
        // SAFETY: no reserved pointer; drop balances a success, on this thread as it isn't
        // Send.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self(std::marker::PhantomData))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: balances `enter`; what was made under it is dropped before.
        unsafe { CoUninitialize() };
    }
}

/// What Windows calls the network the adapter `id` is on.
fn name(id: GUID) -> windows::core::Result<Option<String>> {
    let _com = Com::enter()?;
    // SAFETY: COM is on for this thread until `_com`, declared first, is dropped last;
    // each call only fills what it's handed.
    unsafe {
        let manager: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
        let connections = manager.GetNetworkConnections()?;
        loop {
            let mut next: [Option<INetworkConnection>; 1] = [None];
            let mut got = 0;
            connections.Next(&mut next, Some(&mut got))?;
            let [Some(connection)] = next else {
                return Ok(None);
            };
            if connection.GetAdapterId().is_ok_and(|a| a == id) {
                let name = connection.GetNetwork()?.GetName()?.to_string();
                return Ok(Some(name).filter(|n| !n.is_empty()));
            }
        }
    }
}

/// Every IPv4 address of the adapters that are up.
fn adapters() -> Vec<Adapter> {
    /// What Microsoft says to start with: most PCs fit in it.
    const FIRST: u32 = 15 * 1024;
    let mut size = FIRST;
    let mut room: Vec<u64> = Vec::new();
    // The list can grow between two calls: a few tries.
    for _ in 0..3 {
        // In u64s, for the alignment of what's written there.
        room = vec![0; (size as usize).div_ceil(8)];
        // SAFETY: `room` holds `size` bytes, aligned.
        let done = unsafe {
            ip::GetAdaptersAddresses(
                u32::from(AF_INET.0),
                ip::GAA_FLAG_INCLUDE_GATEWAYS
                    | ip::GAA_FLAG_SKIP_ANYCAST
                    | ip::GAA_FLAG_SKIP_MULTICAST
                    | ip::GAA_FLAG_SKIP_DNS_SERVER,
                None,
                Some(room.as_mut_ptr().cast()),
                &mut size,
            )
        };
        match WIN32_ERROR(done) {
            NO_ERROR => break,
            ERROR_BUFFER_OVERFLOW => room.clear(),
            _ => return Vec::new(),
        }
    }
    if room.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut next = room.as_ptr().cast::<ip::IP_ADAPTER_ADDRESSES_LH>();
    // SAFETY: a list Windows wrote into `room`, which lives until the end of the function;
    // each pointer in it is null or into it.
    unsafe {
        while let Some(a) = next.as_ref() {
            next = a.Next;
            if a.OperStatus != ndis::IfOperStatusUp {
                continue;
            }
            let mut id = GUID::zeroed();
            let has_id = ip::ConvertInterfaceLuidToGuid(&a.Luid, &mut id) == NO_ERROR;
            let mut address = a.FirstUnicastAddress.cast_const();
            while let Some(u) = address.as_ref() {
                address = u.Next;
                let Some(s) = u.Address.lpSockaddr.as_ref() else {
                    continue;
                };
                if s.sa_family == AF_INET {
                    let s = &*u.Address.lpSockaddr.cast::<SOCKADDR_IN>();
                    let at = Ipv4Addr::from(u32::from_be(s.sin_addr.S_un.S_addr));
                    found.push(Adapter {
                        address: at,
                        dead_end: a.FirstGatewayAddress.is_null(),
                        metric: a.Ipv4Metric,
                        wifi: a.IfType == ip::IF_TYPE_IEEE80211,
                        speed: Some(a.TransmitLinkSpeed).filter(|s| !matches!(*s, 0 | u64::MAX)),
                        id: has_id.then_some(id),
                    });
                }
            }
        }
    }
    found
}
