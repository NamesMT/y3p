//! From which network address a request comes.

use std::net::{IpAddr, SocketAddr};

/// A network of proxies, such as `127.0.0.1` or `10.0.0.0/8`.
#[derive(Clone, Copy)]
pub struct Network {
    address: IpAddr,
    bits: u32,
}

impl Network {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (address, bits) = match text.split_once('/') {
            Some((address, bits)) => (address, Some(bits)),
            None => (text, None),
        };
        let address: IpAddr = address.parse().ok()?;
        let all = if address.is_ipv4() { 32 } else { 128 };
        let bits = match bits {
            Some(bits) if bits.bytes().all(|digit| digit.is_ascii_digit()) => bits.parse().ok()?,
            Some(_) => return None,
            None => all,
        };
        (bits <= all).then_some(Self { address, bits })
    }

    pub(crate) fn has(&self, other: IpAddr) -> bool {
        self.address.is_ipv4() == other.is_ipv4()
            && first(self.address, self.bits) == first(other, self.bits)
    }
}

/// The first bits of an address. All others are zero.
fn first(address: IpAddr, bits: u32) -> u128 {
    let number = match address {
        IpAddr::V4(address) => u128::from(address.to_bits()) << 96,
        IpAddr::V6(address) => address.to_bits(),
    };
    let others = 128_u32.saturating_sub(bits);
    number & u128::MAX.checked_shl(others).unwrap_or(0)
}

/// The address that sent the request. What `X-Forwarded-For` says counts only as far as
/// listed proxies wrote it: each adds the address that it sees at the end.
pub(crate) fn client<'a>(
    peer: IpAddr,
    proxies: &[Network],
    forwarded: impl DoubleEndedIterator<Item = &'a str>,
) -> IpAddr {
    let mut client = peer.to_canonical();
    for text in forwarded.rev().flat_map(|line| line.rsplit(',')) {
        if !proxies.iter().any(|proxy| proxy.has(client)) {
            break;
        }
        let text = text.trim();
        let Some(address) = text
            .parse()
            .ok()
            .or_else(|| text.parse().ok().map(|address: SocketAddr| address.ip()))
        else {
            break;
        };
        client = address.to_canonical();
    }
    client
}

/// What counts as one address: for IPv6 the first 64 bits, which one customer gets.
pub(crate) fn group(address: IpAddr) -> (bool, u128) {
    (address.is_ipv4(), first(address, 64))
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;

    use super::{Network, client, group};

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn a_network_has_its_addresses() {
        for (network, inside, outside) in [
            ("127.0.0.1", "127.0.0.1", "127.0.0.2"),
            ("10.0.0.0/8", "10.255.1.2", "11.0.0.0"),
            ("fd00::/8", "fd12::1", "fe00::1"),
            ("0.0.0.0/0", "255.1.1.1", "::1"),
            ("::1", "::1", "::2"),
        ] {
            let network = Network::parse(network).unwrap();
            assert!(network.has(ip(inside)));
            assert!(!network.has(ip(outside)));
        }
        for text in [
            "",
            "10.0.0.0/33",
            "10.0.0.0/",
            "10.0.0.0/+8",
            "::/129",
            "localhost",
        ] {
            assert!(Network::parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn only_listed_proxies_say_who_asks() {
        let proxies = [Network::parse("10.0.0.0/8").unwrap()];
        for (peer, forwarded, expected) in [
            ("1.1.1.1", vec!["2.2.2.2"], "1.1.1.1"),
            ("10.0.0.1", vec![], "10.0.0.1"),
            ("10.0.0.1", vec!["2.2.2.2"], "2.2.2.2"),
            // The client wrote the first one itself.
            ("10.0.0.1", vec!["3.3.3.3, 2.2.2.2"], "2.2.2.2"),
            ("10.0.0.1", vec!["3.3.3.3", "2.2.2.2"], "2.2.2.2"),
            ("10.0.0.1", vec!["2.2.2.2, 10.0.0.2"], "2.2.2.2"),
            ("10.0.0.1", vec!["2.2.2.2, nobody"], "10.0.0.1"),
            ("::ffff:10.0.0.1", vec!["[2001:db8::1]:443"], "2001:db8::1"),
            ("10.0.0.1", vec!["::ffff:2.2.2.2"], "2.2.2.2"),
        ] {
            let client = client(ip(peer), &proxies, forwarded.iter().copied());
            assert_eq!(client, ip(expected), "{peer} {forwarded:?}");
        }
    }

    #[test]
    fn ipv6_counts_by_its_first_half() {
        assert_eq!(group(ip("2001:db8::1")), group(ip("2001:db8::2:0:0:1")));
        assert_ne!(group(ip("2001:db8::1")), group(ip("2001:db8:0:1::1")));
        assert_ne!(group(ip("1.1.1.1")), group(ip("1.1.1.2")));
        assert_ne!(group(ip("0.0.0.0")), group(ip("::")));
    }
}
