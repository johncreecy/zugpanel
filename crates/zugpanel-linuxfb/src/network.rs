use std::net::{IpAddr, Ipv4Addr, UdpSocket};

use zugpanel_engine::NetworkInfo;

use crate::system::read_text;

const ROUTES_PATH: &str = "/proc/net/route";
const NAME_SERVERS_PATH: &str = "/etc/resolv.conf";

// the route flag that says the route goes through a gateway
const GATEWAY_FLAG: u32 = 0x2;

// the port that is asked about when finding the own address, nothing is ever sent to it
const ANY_PORT: u16 = 9;

/// Where the traffic of the machine leaves for the rest of the network
#[derive(Clone, Debug, PartialEq)]
pub struct DefaultRoute {
    pub interface: String,
    pub gateway: Ipv4Addr,
}

/// Reads what the machine knows about its network
/// Anything it does not know, like the gateway of a machine that is offline, is None
pub fn read_network_info() -> NetworkInfo {
    let route = read_text(ROUTES_PATH).and_then(|text| parse_default_route(&text));

    let address = route
        .as_ref()
        .and_then(|route| find_own_address(route.gateway));

    NetworkInfo {
        interface: route.as_ref().map(|route| route.interface.clone()),
        address,
        gateway: route.map(|route| IpAddr::V4(route.gateway)),
        dns: read_text(NAME_SERVERS_PATH).and_then(|text| parse_first_name_server(&text)),
    }
}

// The address the machine uses to reach the gateway
// Connecting a UDP socket sends nothing, it only makes the system pick the address it would send from
fn find_own_address(gateway: Ipv4Addr) -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect((gateway, ANY_PORT)).ok()?;

    Some(socket.local_addr().ok()?.ip())
}

/// The route that leads out of the local network, from the text of /proc/net/route
/// A line looks like "eth0  00000000  0100A8C0  0003  0 0 100  00000000  0 0 0"
/// the columns are the interface, destination, gateway, flags, and further down the metric
/// A destination of all zeros is every address, the default route
/// When there are several default routes, the one with the lowest metric wins
pub fn parse_default_route(text: &str) -> Option<DefaultRoute> {
    text.lines()
        .skip(1)
        .filter_map(parse_default_route_line)
        .min_by_key(|(metric, _)| *metric)
        .map(|(_, route)| route)
}

// The metric and the route of one line, None when the line is not a default route through a gateway
fn parse_default_route_line(line: &str) -> Option<(u32, DefaultRoute)> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() < 7 {
        return None;
    }

    if fields[1] != "00000000" {
        return None;
    }

    let flags = u32::from_str_radix(fields[3], 16).ok()?;
    if flags & GATEWAY_FLAG == 0 {
        return None;
    }

    // the kernel writes the address in the byte order of the machine, so it is read back the same way
    let gateway_bits = u32::from_str_radix(fields[2], 16).ok()?;
    let gateway = Ipv4Addr::from(gateway_bits.to_ne_bytes());
    let metric: u32 = fields[6].parse().ok()?;

    let route = DefaultRoute {
        interface: fields[0].to_string(),
        gateway,
    };

    Some((metric, route))
}

/// The first name server, from the text of /etc/resolv.conf
/// A line looks like "nameserver 9.9.9.9", lines that are not an address are skipped
pub fn parse_first_name_server(text: &str) -> Option<IpAddr> {
    text.lines().find_map(|line| {
        let address = line.trim().strip_prefix("nameserver")?;

        address.trim().parse().ok()
    })
}
