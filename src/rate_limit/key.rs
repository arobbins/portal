use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::secret::hash_secret;

const UNKNOWN_IP: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
const IPV6_NETWORK_MASK: u128 = !0 << 64;
const MAX_KEY_LENGTH: usize = 254;

pub(super) fn ip_key(ip: Option<IpAddr>) -> String {
    match ip.unwrap_or(UNKNOWN_IP).to_canonical() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            let network = Ipv6Addr::from_bits(v6.to_bits() & IPV6_NETWORK_MASK);
            format!("{network}/64")
        }
    }
}

pub(super) fn failed_login_key(email: &str, ip: Option<IpAddr>) -> String {
    format!("{} {}", account_key(email), ip_key(ip))
}

pub(super) fn account_key(email: &str) -> String {
    bounded(email.trim().to_lowercase())
}

pub(super) fn client_and_ip_key(client_id: &str, ip: Option<IpAddr>) -> String {
    format!("{} {}", bounded(client_id.to_string()), ip_key(ip))
}

fn bounded(key: String) -> String {
    if key.len() <= MAX_KEY_LENGTH {
        key
    } else {
        hash_secret(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_normalized_and_long_ones_hashed() {
        assert_eq!(account_key("  Ada@Example.TEST "), "ada@example.test");
        assert_eq!(client_and_ip_key("short", None), "short 0.0.0.0");
        let long = "x".repeat(MAX_KEY_LENGTH + 1);
        assert_eq!(
            client_and_ip_key(&long, None),
            format!("{} 0.0.0.0", hash_secret(&long))
        );
        assert!(account_key(&long).len() <= MAX_KEY_LENGTH);
        assert_eq!(ip_key(None), "0.0.0.0");
    }

    fn v6(text: &str) -> Option<IpAddr> {
        Some(text.parse().unwrap())
    }

    #[test]
    fn ipv6_addresses_share_a_key_per_slash_64() {
        assert_eq!(ip_key(v6("2001:db8:1:2:aaaa::1")), "2001:db8:1:2::/64");
        assert_eq!(
            ip_key(v6("2001:db8:1:2:ffff:ffff:ffff:ffff")),
            ip_key(v6("2001:db8:1:2::9"))
        );
        assert_ne!(ip_key(v6("2001:db8:1:2::1")), ip_key(v6("2001:db8:1:3::1")));
    }

    #[test]
    fn ipv4_and_ipv4_mapped_addresses_stay_per_address() {
        assert_eq!(ip_key(v6("203.0.113.7")), "203.0.113.7");
        assert_eq!(ip_key(v6("::ffff:203.0.113.7")), "203.0.113.7");
        assert_ne!(
            ip_key(v6("::ffff:203.0.113.7")),
            ip_key(v6("::ffff:203.0.113.8"))
        );
    }
}
