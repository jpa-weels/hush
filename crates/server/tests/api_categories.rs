mod support;

use addns_core::engine::Reason;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use support::api::{api, Api};

async fn logged() -> Api {
    let mut a = api().await;
    a.login().await;
    a
}

fn service<'a>(v: &'a Value, id: &str) -> &'a Value {
    v.as_array()
        .unwrap()
        .iter()
        .flat_map(|c| c["services"].as_array().unwrap())
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("serviço {id} não está no catálogo"))
}

fn card<'a>(v: &'a Value, id: &str) -> &'a Value {
    v.as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("cartão {id}"))
}

#[tokio::test]
async fn catalog_lists_the_cards_and_starts_all_off() {
    let a = logged().await;
    let (s, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(s, StatusCode::OK);
    let ids: Vec<_> = v.as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids, ["social", "messages", "video", "shopping", "bets", "games", "adult", "safesearch", "bypass"]);
    let tiktok = service(&v, "tiktok");
    assert_eq!(tiktok["name"], "TikTok");
    assert!(tiktok["domains"].as_array().unwrap().contains(&json!("tiktok.com")));
    assert!(v.as_array().unwrap().iter().flat_map(|c| c["services"].as_array().unwrap()).all(|s| s["enabled"] == false));
}

#[tokio::test]
async fn turning_one_service_on_blocks_its_domains_at_once() {
    let a = logged().await;
    let (s, _, _) = a.call(Method::PUT, "/api/categories", Some(json!({"services": ["tiktok"], "enabled": true}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let engine = a.api.app.engine.load();
    assert_eq!(engine.decide("v16m.tiktokcdn.com").reason, Reason::Category { service: "TikTok".into() });
    assert_eq!(engine.decide("youtube.com").reason, Reason::None, "só o TikTok");

    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(service(&v, "tiktok")["enabled"], true);
    assert_eq!(service(&v, "instagram")["enabled"], false);
}

#[tokio::test]
async fn the_card_switch_turns_every_service_on_and_one_can_be_turned_back_off() {
    let a = logged().await;
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    let all: Vec<Value> = card(&v, "social")["services"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
    a.call(Method::PUT, "/api/categories", Some(json!({"services": all, "enabled": true}))).await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["linkedin"], "enabled": false}))).await;

    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(service(&v, "facebook")["enabled"], true);
    assert_eq!(service(&v, "linkedin")["enabled"], false);
    let engine = a.api.app.engine.load();
    assert!(matches!(engine.decide("www.instagram.com").reason, Reason::Category { .. }));
    assert_eq!(engine.decide("www.linkedin.com").reason, Reason::None);
}

#[tokio::test]
async fn a_release_rule_still_wins_over_a_card() {
    let a = logged().await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["youtube"], "enabled": true}))).await;
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "allow", "domain": "youtube.com"}))).await;
    assert_eq!(a.api.app.engine.load().decide("www.youtube.com").reason, Reason::ManualAllow);
}

#[tokio::test]
async fn unknown_service_is_refused() {
    let a = logged().await;
    let (s, _, _) = a.call(Method::PUT, "/api/categories", Some(json!({"services": ["orkut"], "enabled": true}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn adult_list_service_is_a_real_list_shown_in_listas() {
    let a = logged().await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["nsfw-list"], "enabled": true}))).await;
    let lists = a.api.app.db.lists_all().await.unwrap();
    let nsfw = lists.iter().find(|l| l.url.ends_with("/adblock/nsfw.txt")).expect("lista criada");
    assert!(nsfw.enabled);
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(service(&v, "nsfw-list")["enabled"], true);

    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["nsfw-list"], "enabled": false}))).await;
    let lists = a.api.app.db.lists_all().await.unwrap();
    assert_eq!(lists.iter().filter(|l| l.url.ends_with("/adblock/nsfw.txt")).count(), 1, "não duplica");
    assert!(!lists.iter().find(|l| l.url.ends_with("/adblock/nsfw.txt")).unwrap().enabled);
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(service(&v, "nsfw-list")["enabled"], false);
}

#[tokio::test]
async fn needs_login() {
    let a = api().await;
    let (s, _, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn lunch_schedule_releases_social_networks_and_blocks_again_after() {
    // Monday 2026-12-21, 12:30 in Brasília (15:30 UTC).
    addns::categories::set_clock(Some(1_797_865_200_000 + 30 * 60_000));
    let a = logged().await;
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    let all: Vec<Value> = card(&v, "social")["services"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
    a.call(Method::PUT, "/api/categories", Some(json!({"services": all, "enabled": true}))).await;
    let lunch = json!({"target": "social", "schedules": [{"days": [1, 2, 3, 4, 5], "from": "12:00", "to": "13:30", "action": "allow"}]});
    let (s, _, _) = a.call(Method::PUT, "/api/categories/schedules", Some(lunch)).await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    assert_eq!(a.api.app.engine.load().decide("www.instagram.com").reason, Reason::None, "liberado no almoço");
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    let insta = service(&v, "instagram");
    assert_eq!((insta["enabled"].clone(), insta["blocked_now"].clone()), (json!(true), json!(false)));
    assert_eq!(insta["next_change"]["time"], "13:30");
    assert_eq!(card(&v, "social")["schedules"][0]["to"], "13:30");

    // 13:31: the window closed.
    addns::categories::set_clock(Some(1_797_865_200_000 + 91 * 60_000));
    addns::updater::rebuild_engine(&a.api.app).await.unwrap();
    assert!(matches!(a.api.app.engine.load().decide("www.instagram.com").reason, Reason::Category { .. }));
    addns::categories::set_clock(None);
}

#[tokio::test]
async fn bad_schedules_are_refused_with_a_message() {
    let a = logged().await;
    for (target, from, to) in [("social", "12:00", "12:00"), ("orkut", "12:00", "13:00"), ("nsfw-list", "12:00", "13:00"), ("social", "24:10", "13:00")] {
        let body = json!({"target": target, "schedules": [{"days": [1], "from": from, "to": to, "action": "allow"}]});
        let (s, v, _) = a.call(Method::PUT, "/api/categories/schedules", Some(body)).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{target} {from}-{to}");
        assert!(v["error"].as_str().is_some_and(|e| !e.is_empty()), "{v}");
    }
}

/// Asks the DNS for `name` as if it came from `client`; true when it answers 0.0.0.0.
async fn blocked_for(a: &Api, client: &str, name: &str) -> bool {
    use hickory_proto::op::{Message, MessageType, OpCode, Query};
    use hickory_proto::rr::{Name, RData, RecordType};
    let mut m = Message::new(7, MessageType::Query, OpCode::Query);
    m.metadata.recursion_desired = true;
    m.add_query(Query::query(Name::from_ascii(name).unwrap(), RecordType::A));
    let r = addns::dns::handle(&a.api.app, client.parse().unwrap(), &m).await;
    r.answers.iter().any(|rec| matches!(&rec.data, RData::A(ip) if ip.0.is_unspecified()))
}

#[tokio::test]
async fn whole_day_rule_for_the_kids_phone_only_blocks_that_phone() {
    let a = logged().await;
    let kid = json!({"target": "social", "schedules": [{"days": [1, 2, 3, 4, 5, 6, 7], "from": "00:00", "to": "24:00", "action": "block", "devices": ["192.168.0.20"]}]});
    let (s, _, _) = a.call(Method::PUT, "/api/categories/schedules", Some(kid)).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(blocked_for(&a, "192.168.0.20", "www.instagram.com.").await, "celular do filho");
    assert!(!blocked_for(&a, "192.168.0.157", "www.instagram.com.").await, "PC do Jean");

    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(card(&v, "social")["schedules"][0]["devices"], json!(["192.168.0.20"]));
    assert_eq!(service(&v, "instagram")["blocked_now"], false, "a situação mostrada é a da rede");
}

#[tokio::test]
async fn everyone_blocked_except_one_device() {
    let a = logged().await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["youtube"], "enabled": true}))).await;
    let pc = json!({"target": "youtube", "schedules": [{"days": [1, 2, 3, 4, 5, 6, 7], "from": "00:00", "to": "24:00", "action": "allow", "devices": ["192.168.0.157"]}]});
    a.call(Method::PUT, "/api/categories/schedules", Some(pc)).await;
    assert!(!blocked_for(&a, "192.168.0.157", "www.youtube.com.").await);
    assert!(blocked_for(&a, "192.168.0.30", "www.youtube.com.").await);
}

/// Raw DNS answer for `name` asked by `client`.
async fn ask(a: &Api, client: &str, name: &str) -> hickory_proto::op::Message {
    use hickory_proto::op::{Message, MessageType, OpCode, Query};
    use hickory_proto::rr::{Name, RecordType};
    let mut m = Message::new(9, MessageType::Query, OpCode::Query);
    m.metadata.recursion_desired = true;
    m.add_query(Query::query(Name::from_ascii(name).unwrap(), RecordType::A));
    addns::dns::handle(&a.api.app, client.parse().unwrap(), &m).await
}

#[tokio::test]
async fn bypass_card_answers_does_not_exist_to_the_signals_firefox_and_iphone_look_for() {
    use hickory_proto::op::ResponseCode;
    let a = logged().await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["doh", "private-relay", "vpn"], "enabled": true}))).await;
    for signal in ["use-application-dns.net.", "mask.icloud.com.", "mask-h2.icloud.com."] {
        assert_eq!(ask(&a, "192.168.0.20", signal).await.metadata.response_code, ResponseCode::NXDomain, "{signal}");
    }
    assert!(blocked_for(&a, "192.168.0.20", "dns.google.").await);
    assert!(blocked_for(&a, "192.168.0.20", "chrome.cloudflare-dns.com.").await);
    assert!(blocked_for(&a, "192.168.0.20", "api.nordvpn.com.").await);
    // iCloud itself keeps working: only the relay is cut.
    assert!(!blocked_for(&a, "192.168.0.20", "www.icloud.com.").await);
}

#[tokio::test]
async fn a_signal_blocked_by_anything_else_also_answers_does_not_exist() {
    use hickory_proto::op::ResponseCode;
    // With the card off, a list or a rule that blocks the signal must not answer 0.0.0.0:
    // Firefox reads an address as "keep your own DNS".
    let a = logged().await;
    for d in ["use-application-dns.net", "mask.icloud.com", "ads.example.com"] {
        a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": d}))).await;
    }
    for signal in ["use-application-dns.net.", "mask.icloud.com."] {
        assert_eq!(ask(&a, "192.168.0.20", signal).await.metadata.response_code, ResponseCode::NXDomain, "{signal}");
    }
    let ad = ask(&a, "192.168.0.20", "ads.example.com.").await;
    assert_eq!(ad.metadata.response_code, ResponseCode::NoError, "um bloqueio comum segue o modo escolhido");
    assert!(!ad.answers.is_empty());
}

#[tokio::test]
async fn a_profile_carries_its_rules_to_every_device_in_it() {
    let a = logged().await;
    let (s, v, _) = a.call(Method::PUT, "/api/groups", Some(json!({"groups": [{"name": "Crianças", "devices": ["192.168.0.20"]}]}))).await;
    assert_eq!(s, StatusCode::OK);
    let id = v[0]["id"].as_str().unwrap().to_string();
    let rule = json!({"target": "social", "schedules": [{"days": [1, 2, 3, 4, 5, 6, 7], "from": "00:00", "to": "24:00", "action": "block", "devices": [format!("group:{id}")]}]});
    let (s, _, _) = a.call(Method::PUT, "/api/categories/schedules", Some(rule)).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(blocked_for(&a, "192.168.0.20", "www.instagram.com.").await);
    assert!(!blocked_for(&a, "192.168.0.21", "www.instagram.com.").await);

    // A new phone joins the profile: the rule follows.
    a.call(Method::PUT, "/api/groups", Some(json!({"groups": [{"id": id, "name": "Crianças", "devices": ["192.168.0.20", "192.168.0.21"]}]}))).await;
    assert!(blocked_for(&a, "192.168.0.21", "www.instagram.com.").await);
    let (_, v, _) = a.call(Method::GET, "/api/groups", None).await;
    assert_eq!(v[0]["devices"], json!(["192.168.0.20", "192.168.0.21"]));

    // Deleting the profile deletes the rules that only named it.
    a.call(Method::PUT, "/api/groups", Some(json!({"groups": []}))).await;
    assert!(!blocked_for(&a, "192.168.0.20", "www.instagram.com.").await);
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(card(&v, "social")["schedules"], json!([]));
}

#[tokio::test]
async fn profiles_need_a_unique_name_and_real_devices() {
    let a = logged().await;
    for body in [
        json!({"groups": [{"name": " ", "devices": []}]}),
        json!({"groups": [{"name": "Casa", "devices": []}, {"name": "casa", "devices": []}]}),
        json!({"groups": [{"name": "Casa", "devices": ["celular"]}]}),
    ] {
        let (s, _, _) = a.call(Method::PUT, "/api/groups", Some(body.clone())).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{body}");
    }
}

/// Answers every name with 203.0.113.<n> and remembers what was asked.
struct EchoFwd(std::sync::Arc<std::sync::Mutex<Vec<String>>>);
#[async_trait::async_trait]
impl addns::upstream::Forwarder for EchoFwd {
    async fn resolve(&self, name: &hickory_proto::rr::Name, _: hickory_proto::rr::RecordType) -> Result<addns::upstream::Answer, addns::upstream::ForwardError> {
        use hickory_proto::rr::{rdata::A, RData, Record};
        self.0.lock().unwrap().push(name.to_ascii());
        let rec = Record::from_rdata(name.clone(), 60, RData::A(A(std::net::Ipv4Addr::new(203, 0, 113, 7))));
        Ok(addns::upstream::Answer { rcode: hickory_proto::op::ResponseCode::NoError, records: vec![rec], upstream: "eco".into() })
    }
}

#[tokio::test]
async fn safe_search_answers_google_with_the_forced_safe_address() {
    use hickory_proto::rr::RData;
    let a = logged().await;
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    a.api.app.set_forwarder(Box::new(EchoFwd(asked.clone())));
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["google-safe", "youtube-strict"], "enabled": true}))).await;
    let pc = json!({"target": "safesearch", "schedules": [{"days": [1, 2, 3, 4, 5, 6, 7], "from": "00:00", "to": "24:00", "action": "allow", "devices": ["192.168.0.157"]}]});
    a.call(Method::PUT, "/api/categories/schedules", Some(pc)).await;

    let r = ask(&a, "192.168.0.20", "www.google.com.br.").await;
    let cname = r.answers.iter().find_map(|rec| match &rec.data { RData::CNAME(c) => Some(c.0.to_ascii()), _ => None });
    assert_eq!(cname.as_deref(), Some("forcesafesearch.google.com."));
    assert!(r.answers.iter().any(|rec| matches!(rec.data, RData::A(_))), "vem também o endereço da busca segura");
    assert!(asked.lock().unwrap().contains(&"forcesafesearch.google.com.".to_string()));

    let r = ask(&a, "192.168.0.20", "m.youtube.com.").await;
    assert!(r.answers.iter().any(|rec| matches!(&rec.data, RData::CNAME(c) if c.0.to_ascii() == "restrict.youtube.com.")));
    let r = ask(&a, "192.168.0.157", "www.google.com.br.").await;
    assert!(!r.answers.iter().any(|rec| matches!(rec.data, RData::CNAME(_))), "o PC do Jean ficou de fora");
    let r = ask(&a, "192.168.0.20", "mail.google.com.").await;
    assert!(!r.answers.iter().any(|rec| matches!(rec.data, RData::CNAME(_))), "o Gmail não muda");
}

#[tokio::test]
async fn usage_shows_each_service_a_device_used_with_minutes_and_blocked_tries() {
    let a = logged().await;
    // start of the current minute, so the two queries 5 s apart always share a minute
    let now = addns::categories::now_ms();
    let now = now - now % 60_000;
    let rows: Vec<(i64, &str, &str, &str)> = vec![
        (now - 10 * 60_000, "192.168.0.20", "i.instagram.com", "allow"),
        (now - 10 * 60_000 + 5_000, "192.168.0.20", "scontent.cdninstagram.com", "allow"),
        (now - 8 * 60_000, "192.168.0.20", "i.instagram.com", "block"),
        (now - 2 * 60_000, "192.168.0.20", "www.instagram.com", "block"),
        (now - 60_000, "192.168.0.20", "www.tiktok.com", "allow"),
        (now - 60_000, "192.168.0.20", "example.com", "allow"),
        (now - 60_000, "192.168.0.21", "www.instagram.com", "allow"),
        (now - 9 * 86_400_000, "192.168.0.20", "www.instagram.com", "allow"),
    ];
    a.api.app.db.call(move |c| {
        for (ts, client, domain, action) in &rows {
            c.execute(
                "INSERT INTO query_log (ts_ms, client, domain, qtype, action, reason, upstream, elapsed_us, cached) VALUES (?1, ?2, ?3, 1, ?4, '{\"kind\":\"none\"}', NULL, 1, 0)",
                rusqlite::params![ts, client, domain, action],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();

    let (s, v, _) = a.call(Method::GET, "/api/usage?client=192.168.0.20&days=7", None).await;
    assert_eq!(s, StatusCode::OK);
    let list = v["services"].as_array().unwrap();
    assert_eq!(list[0]["service"], "instagram", "o mais usado primeiro");
    assert_eq!((list[0]["queries"].clone(), list[0]["blocked"].clone(), list[0]["minutes"].clone()), (json!(4), json!(2), json!(3)));
    assert_eq!(list[0]["card_name"], "Redes sociais");
    assert!(list.iter().any(|x| x["service"] == "tiktok"));
    assert_eq!(list.len(), 2, "example.com não é de nenhum serviço");
}

#[tokio::test]
async fn adult_card_can_block_search_engines_without_a_safe_mode_and_google_covers_other_countries() {
    let a = logged().await;
    a.call(Method::PUT, "/api/categories", Some(json!({"services": ["unfiltered-search", "google-safe"], "enabled": true}))).await;
    let engine = a.api.app.engine.load();
    for d in ["yandex.ru", "search.brave.com", "br.search.yahoo.com"] {
        assert!(matches!(engine.decide(d).reason, Reason::Category { .. }), "{d} bloqueado");
    }
    assert!(matches!(engine.decide("www.google.pt").reason, Reason::SafeSearch { .. }));
    assert_eq!(engine.decide("www.yahoo.com").reason, Reason::None, "o portal do Yahoo continua");
}

#[tokio::test]
async fn cards_follow_the_language() {
    let a = logged().await;
    a.call(Method::PUT, "/api/language", Some(json!({"language": "es"}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(card(&v, "social")["name"], "Redes sociales");
    assert_eq!(service(&v, "doh")["name"], "DNS seguro (navegadores y Android)");
    a.call(Method::PUT, "/api/language", Some(json!({"language": "en"}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/categories", None).await;
    assert_eq!(card(&v, "social")["name"], "Social networks");
    assert_eq!(service(&v, "facebook")["name"], "Facebook");
}
