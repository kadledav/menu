//! Who asks for a login, as far as the network can tell.

use std::fmt;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use axum::http::HeaderMap;

const FORWARDED_FOR: &str = "x-forwarded-for";

/// The address a request came from, and the one that a proxy sent it for.
///
/// Behind a proxy everybody comes from its address, and only the last entry of
/// `X-Forwarded-For` tells them apart: that is whom the proxy itself saw, while the
/// ones before it are whatever the client sent. Whoever reaches the app past the proxy
/// can write anything there. Then the address they came from is another one than the
/// proxy's, so they never pass for a phone behind it; they only look like many clients,
/// and those have a limit together.
///
/// Phones that the network hides behind one address (a proxy in front of the proxy,
/// some set-ups of Docker) are one client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Client {
    peer: Option<IpAddr>,
    sent_for: Option<IpAddr>,
}

impl Client {
    pub fn new(peer: Option<IpAddr>, headers: &HeaderMap, is_behind_proxy: bool) -> Self {
        let sent_for = || {
            let last = headers.get_all(FORWARDED_FOR).iter().next_back()?;
            address(last.to_str().ok()?.rsplit(',').next()?.trim())
        };
        Self {
            peer: peer.map(network),
            sent_for: is_behind_proxy.then(sent_for).flatten().map(network),
        }
    }
}

impl fmt::Display for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.sent_for.or(self.peer) {
            Some(address) => address.fmt(f),
            None => f.write_str("unknown"),
        }
    }
}

/// Some proxies add the port, and Go adds the interface to a link-local address.
fn address(text: &str) -> Option<IpAddr> {
    let with_port = || text.parse().ok().map(|address: SocketAddr| address.ip());
    let plain = text.split('%').next().unwrap_or(text);
    plain.parse().ok().or_else(with_port)
}

/// One device has as many addresses of IPv6 as it wants, all in one /64.
fn network(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => {
            let prefix = u128::from(address) & !u128::from(u64::MAX);
            Ipv6Addr::from(prefix).into()
        }
        address => address,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROXY: &str = "172.18.0.2";

    fn client(peer: &str, forwarded: &[&str], is_behind_proxy: bool) -> Client {
        let mut headers = HeaderMap::new();
        for value in forwarded {
            headers.append(FORWARDED_FOR, value.parse().expect("a header"));
        }
        Client::new(peer.parse().ok(), &headers, is_behind_proxy)
    }

    fn behind_proxy(forwarded: &[&str]) -> Client {
        client(PROXY, forwarded, true)
    }

    #[test]
    fn a_proxy_is_believed_only_what_it_saw_itself() {
        let phone = behind_proxy(&["192.168.1.20"]);
        assert_ne!(phone, behind_proxy(&["192.168.1.66"]));
        // What the client made up comes before, in the same header or in another.
        assert_eq!(phone, behind_proxy(&["10.0.0.1, 192.168.1.20"]));
        assert_eq!(phone, behind_proxy(&["10.0.0.1", "192.168.1.20"]));
        // Nobody passes for the phone from elsewhere.
        assert_ne!(phone, client("172.18.0.9", &["192.168.1.20"], true));
    }

    #[test]
    fn without_a_proxy_nobody_chooses_an_address() {
        let guesser = client("192.168.1.66", &[], false);
        assert_eq!(guesser, client("192.168.1.66", &["10.0.0.1"], false));
        assert_ne!(guesser, client("192.168.1.20", &[], false));
    }

    #[test]
    fn one_device_is_one_client_whatever_it_is_written_like() {
        let same = [
            ["2001:db8:0:1::1", "2001:db8:0:1:ffff:ffff:ffff:ffff"],
            ["fe80::1%eth0", "fe80::2"],
            ["::ffff:192.168.1.20", "192.168.1.20"],
            ["192.168.1.20:5000", "192.168.1.20"],
            ["[2001:db8:0:1::1]:5000", "2001:db8:0:1::1"],
            // Not an address: all such requests are only from the proxy.
            ["unknown", ""],
        ];
        for [one, other] in same {
            assert_eq!(behind_proxy(&[one]), behind_proxy(&[other]), "{one}");
        }
        let neighbour = behind_proxy(&["2001:db8:0:2::1"]);
        assert_ne!(neighbour, behind_proxy(&["2001:db8:0:1::1"]));
    }
}
