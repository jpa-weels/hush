use std::net::{IpAddr, SocketAddr};

use addns::config::panel_url;

fn addr(s: &str) -> SocketAddr {
    s.parse().unwrap()
}

fn ip(s: &str) -> Option<IpAddr> {
    Some(s.parse().unwrap())
}

#[test]
fn panel_on_all_interfaces_shows_the_lan_ip() {
    assert_eq!(panel_url(addr("0.0.0.0:3000"), ip("192.168.0.20")), "http://192.168.0.20:3000");
    assert_eq!(panel_url(addr("[::]:3000"), ip("192.168.0.20")), "http://192.168.0.20:3000");
}

#[test]
fn panel_on_all_interfaces_without_network_falls_back_to_this_pc() {
    assert_eq!(panel_url(addr("0.0.0.0:8080"), None), "http://127.0.0.1:8080");
}

#[test]
fn panel_on_a_fixed_ip_shows_that_ip() {
    assert_eq!(panel_url(addr("127.0.0.1:3455"), ip("192.168.0.20")), "http://127.0.0.1:3455");
    assert_eq!(panel_url(addr("[fe80::1]:3000"), None), "http://[fe80::1]:3000");
}
