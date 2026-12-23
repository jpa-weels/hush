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

#[tokio::test]
async fn busy_panel_port_moves_to_the_next_free_one() {
    // hold a port, then ask for it
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let (listener, got) = addns::config::bind_panel(addr(&format!("127.0.0.1:{port}")), 20).await.unwrap();
    assert_ne!(got.port(), port);
    assert!(got.port() > port && got.port() <= port + 20, "procura nas próximas: {got}");
    assert_eq!(listener.local_addr().unwrap(), got);
}

#[tokio::test]
async fn free_panel_port_is_kept() {
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let want = probe.local_addr().unwrap();
    drop(probe);
    let (_l, got) = addns::config::bind_panel(want, 20).await.unwrap();
    assert_eq!(got, want);
}

#[test]
fn saving_the_panel_port_replaces_the_line_and_keeps_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.toml");
    std::fs::write(&p, "# meu comentário\ndns_listen = [\"0.0.0.0:53\"]\n# http_listen = \"0.0.0.0:9999\"\nhttp_listen = \"0.0.0.0:3000\"\ndata_dir = \"data\"\n").unwrap();
    addns::config::save_http_listen(&p, addr("0.0.0.0:3001")).unwrap();
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(text.contains("# meu comentário"));
    assert!(text.contains("# http_listen = \"0.0.0.0:9999\""), "comentário fica");
    assert!(text.contains("http_listen = \"0.0.0.0:3001\"\n"));
    assert!(!text.contains("\nhttp_listen = \"0.0.0.0:3000\""));
    let c = addns::config::Config::load(&p).unwrap();
    assert_eq!(c.http_listen, addr("0.0.0.0:3001"));
    assert_eq!(c.dns_listen, vec![addr("0.0.0.0:53")]);
}

#[test]
fn saving_the_panel_port_without_a_config_creates_one_with_only_that() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.toml");
    addns::config::save_http_listen(&p, addr("0.0.0.0:3002")).unwrap();
    let c = addns::config::Config::load(&p).unwrap();
    assert_eq!(c.http_listen, addr("0.0.0.0:3002"));
    assert_eq!(c.dns_listen, addns::config::Config::default().dns_listen, "o resto segue o padrão");
}
