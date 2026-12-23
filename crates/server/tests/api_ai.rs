mod support;

use addns::ai::{Category, Classified, Classifier, Reply, Usage};
use async_trait::async_trait;
use axum::http::{Method, StatusCode};
use serde_json::json;
use support::api::{api, Api};

struct FakeAi;

#[async_trait]
impl Classifier for FakeAi {
    async fn classify(&self, _model: &str, _key: &str, domains: &[String]) -> anyhow::Result<Reply> {
        let verdicts = domains
            .iter()
            .map(|d| Classified {
                domain: d.clone(),
                category: if d.starts_with("ads.") { Category::Ad } else { Category::Normal },
                reason: format!("motivo de {d}"),
            })
            .collect();
        Ok(Reply { verdicts, usage: Usage { input: 1000, cached: 0, output: 200 } })
    }
}

async fn ready() -> Api {
    let mut a = api().await;
    a.login().await;
    a.api.app.ai.set_classifier(Box::new(FakeAi));
    let (s, _, _) = a.call(Method::PUT, "/api/ai", Some(json!({"enabled": true, "model": "gpt-6-luna", "api_key": "sk-proj-abcdef123456wxyz"}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    a
}

#[tokio::test]
async fn settings_never_send_the_key_back() {
    let a = ready().await;
    let (s, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["enabled"], true);
    assert_eq!(v["model"], "gpt-6-luna");
    assert_eq!(v["key_set"], true);
    assert_eq!(v["key_hint"], "sk-…wxyz");
    assert!(!v.to_string().contains("abcdef"), "a chave inteira nunca volta");

    // Saving without a key keeps the saved one; an empty key removes it.
    a.call(Method::PUT, "/api/ai", Some(json!({"enabled": false, "model": "gpt-6.2-sol"}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!((v["enabled"].clone(), v["model"].clone(), v["key_set"].clone()), (json!(false), json!("gpt-6.2-sol"), json!(true)));
    a.call(Method::PUT, "/api/ai", Some(json!({"enabled": false, "model": "gpt-6.2-sol", "api_key": ""}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!(v["key_set"], false);
}

#[tokio::test]
async fn spending_is_counted_and_shown_with_the_dollar_rate() {
    let a = ready().await;
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!(v["usage"]["total"]["requests"], 0);
    assert!(v["usd_brl"].is_null(), "sem cotação até a pessoa informar");

    let (s, _, _) = a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["ads.um.com", "dois.com"]}))).await;
    assert_eq!(s, StatusCode::OK);
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    for period in ["day", "month", "total"] {
        let u = &v["usage"][period];
        assert_eq!((u["requests"].clone(), u["input_tokens"].clone(), u["output_tokens"].clone()), (json!(1), json!(1000), json!(200)), "{period}");
        // 1000 × 0,10 + 200 × 0,50, por milhão
        assert!((u["usd"].as_f64().unwrap() - 0.0002).abs() < 1e-12, "{period}: {u}");
    }
    assert_eq!(v["usage"]["unpriced"], json!([]));

    // the rate is saved with the AI settings and the key stays
    let (s, _, _) = a.call(Method::PUT, "/api/ai", Some(json!({"enabled": true, "model": "gpt-6-luna", "usd_brl": 5.42}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!(v["usd_brl"], 5.42);
    assert_eq!(v["key_set"], true);
    // saving without the field keeps it
    a.call(Method::PUT, "/api/ai", Some(json!({"enabled": false, "model": "gpt-6-luna"}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!(v["usd_brl"], 5.42);
    let (s, _, _) = a.call(Method::PUT, "/api/ai", Some(json!({"enabled": false, "model": "gpt-6-luna", "usd_brl": -1}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_model_without_a_known_price_is_listed_apart() {
    let a = ready().await;
    a.call(Method::PUT, "/api/ai", Some(json!({"enabled": true, "model": "gpt-modelo-novo"}))).await;
    a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["tres.com"]}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!(v["usage"]["total"]["input_tokens"], 1000);
    assert_eq!(v["usage"]["total"]["usd"], 0.0);
    assert_eq!(v["usage"]["unpriced"], json!(["gpt-modelo-novo"]));
}

#[tokio::test]
async fn model_is_required() {
    let a = ready().await;
    let (s, _, _) = a.call(Method::PUT, "/api/ai", Some(json!({"enabled": true, "model": "  "}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn review_returns_verdicts_with_reason() {
    let a = ready().await;
    let (s, v, _) = a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["ads.shop.com", "cdn.shop.com"]}))).await;
    assert_eq!(s, StatusCode::OK);
    let rows = v.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let ad = rows.iter().find(|r| r["domain"] == "ads.shop.com").unwrap();
    assert_eq!((ad["block"].clone(), ad["category"].clone(), ad["source"].clone()), (json!(true), json!("ad"), json!("recording")));
    assert_eq!(ad["reason"], "motivo de ads.shop.com");
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!(v["verdicts"], 2);
}

#[tokio::test]
async fn review_without_key_explains_what_to_do() {
    let mut a = api().await;
    a.login().await;
    let (s, v, _) = a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["ads.shop.com"]}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(v["error"].as_str().unwrap().contains("Configurações"));
    let (s, _, _) = a.call(Method::GET, "/api/ai/models", None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn clearing_verdicts_lets_domains_be_analyzed_again() {
    let a = ready().await;
    a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["ads.shop.com"]}))).await;
    assert_eq!(a.call(Method::DELETE, "/api/ai/verdicts", None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(a.api.app.ai.lookup("ads.shop.com"), None);
    let (_, v, _) = a.call(Method::GET, "/api/ai", None).await;
    assert_eq!(v["verdicts"], 0);
}

#[tokio::test]
async fn automatico_list_shows_the_ai_seal() {
    let a = ready().await;
    let now = addns::db::now_ms();
    a.api
        .app
        .db
        .call(move |c| {
            let ins = "INSERT INTO query_log (ts_ms, client, domain, qtype, action, reason, upstream, elapsed_us, cached) VALUES (?1, '192.168.0.5', ?2, 1, ?3, ?4, NULL, 1, 0)";
            c.execute(ins, rusqlite::params![now - 5000, "ads.shop.com", "block", r#"{"kind":"auto","score":65}"#])?;
            c.execute(ins, rusqlite::params![now - 1000, "ads.shop.com", "block", r#"{"kind":"ai_block"}"#])?;
            c.execute(ins, rusqlite::params![now - 4000, "push.tracking.com", "block", r#"{"kind":"auto","score":45}"#])?;
            Ok(())
        })
        .await
        .unwrap();
    a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["ads.shop.com"]}))).await;

    let (_, v, _) = a.call(Method::GET, "/api/auto", None).await;
    let rows = v.as_array().unwrap();
    assert_eq!(rows.len(), 2, "um domínio aparece uma vez só: {v}");
    let ad = rows.iter().find(|r| r["domain"] == "ads.shop.com").unwrap();
    assert_eq!(ad["kind"], "ai_block", "situação mais recente");
    assert_eq!(ad["count"], 2);
    assert_eq!(ad["score"], 65);
    assert_eq!(ad["ai"]["block"], true);
    assert_eq!(ad["ai"]["reason"], "motivo de ads.shop.com");
    let waiting = rows.iter().find(|r| r["domain"] == "push.tracking.com").unwrap();
    assert!(waiting["ai"].is_null());
}

#[tokio::test]
async fn ai_routes_require_login() {
    let a = api().await;
    for (m, uri) in [(Method::GET, "/api/ai"), (Method::PUT, "/api/ai"), (Method::GET, "/api/ai/models"), (Method::POST, "/api/ai/review"), (Method::DELETE, "/api/ai/verdicts")] {
        let body = (m == Method::PUT || m == Method::POST).then(|| json!({"enabled": true, "model": "x", "domains": []}));
        assert_eq!(a.call(m.clone(), uri, body).await.0, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn recorded_domains_show_the_ai_verdict() {
    let a = ready().await;
    let (_, v, _) = a.call(Method::POST, "/api/record/start", Some(json!({"client": "192.168.0.9"}))).await;
    let id = v["id"].as_u64().unwrap();
    let now = addns::db::now_ms();
    a.api
        .app
        .db
        .call(move |c| {
            let ins = "INSERT INTO query_log (ts_ms, client, domain, qtype, action, reason, upstream, elapsed_us, cached) VALUES (?1, '192.168.0.9', ?2, 1, 'allow', '{\"kind\":\"none\"}', NULL, 1, 0)";
            c.execute(ins, rusqlite::params![now, "ads.shop.com"])?;
            c.execute(ins, rusqlite::params![now, "cdn.shop.com"])?;
            Ok(())
        })
        .await
        .unwrap();
    a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["ads.shop.com", "cdn.shop.com"]}))).await;
    let (_, v, _) = a.call(Method::POST, &format!("/api/record/{id}/stop"), None).await;
    let status = |d: &str| v.as_array().unwrap().iter().find(|r| r["domain"] == d).unwrap()["status"].clone();
    assert_eq!(status("ads.shop.com"), "blocked_ai");
    assert_eq!(status("cdn.shop.com"), "allowed_ai");
}

#[tokio::test]
async fn old_auto_rows_say_if_they_are_still_caught_and_can_be_analyzed_now() {
    let a = ready().await;
    // Automático as in a real install: Rigoroso.
    let mut input = addns_core::engine::EngineInput::default();
    input.auto = addns_core::auto::AutoConfig { mode: addns_core::auto::AutoMode::Block, threshold: 40 };
    a.api.app.engine.store(std::sync::Arc::new(addns_core::engine::Engine::build(input)));
    let now = addns::db::now_ms();
    a.api
        .app
        .db
        .call(move |c| {
            let ins = "INSERT INTO query_log (ts_ms, client, domain, qtype, action, reason, upstream, elapsed_us, cached) VALUES (?1, '192.168.0.5', ?2, 1, 'block', ?3, NULL, 1, 0)";
            // Caught by the old version (neighbors alone); the current one lets it through.
            c.execute(ins, rusqlite::params![now - 9000, "push.apple.com", r#"{"kind":"auto","score":40}"#])?;
            // Still caught today, never reviewed.
            c.execute(ins, rusqlite::params![now - 8000, "ads.tracking.shop.com", r#"{"kind":"auto","score":65}"#])?;
            Ok(())
        })
        .await
        .unwrap();

    let (_, v, _) = a.call(Method::GET, "/api/auto", None).await;
    let row = |v: &serde_json::Value, d: &str| v.as_array().unwrap().iter().find(|r| r["domain"] == d).unwrap().clone();
    assert_eq!(row(&v, "push.apple.com")["caught_now"], false);
    assert_eq!(row(&v, "ads.tracking.shop.com")["caught_now"], true);

    let (s, r, _) = a.call(Method::POST, "/api/ai/review-auto", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(r["reviewed"], 1, "só o que ainda é pego e não tem resposta");
    let (_, v, _) = a.call(Method::GET, "/api/auto", None).await;
    assert_eq!(row(&v, "ads.tracking.shop.com")["ai"]["block"], true);
    assert!(row(&v, "push.apple.com")["ai"].is_null());
}

#[tokio::test]
async fn automatico_rows_carry_the_current_situation() {
    let a = ready().await;
    let mut input = addns_core::engine::EngineInput::default();
    input.auto = addns_core::auto::AutoConfig { mode: addns_core::auto::AutoMode::Block, threshold: 40 };
    a.api.app.engine.store(std::sync::Arc::new(addns_core::engine::Engine::build(input)));
    let now = addns::db::now_ms();
    a.api
        .app
        .db
        .call(move |c| {
            let ins = "INSERT INTO query_log (ts_ms, client, domain, qtype, action, reason, upstream, elapsed_us, cached) VALUES (?1, '192.168.0.5', ?2, 1, 'block', ?3, NULL, 1, 0)";
            for (d, s) in [("iphone-ld.apple.com", 40), ("ads.tracking.shop.com", 65), ("ads.other.com", 45)] {
                c.execute(ins, rusqlite::params![now - 9000, d, format!(r#"{{"kind":"auto","score":{s}}}"#)])?;
            }
            Ok(())
        })
        .await
        .unwrap();
    let situation = |v: &serde_json::Value, d: &str| v.as_array().unwrap().iter().find(|r| r["domain"] == d).unwrap()["now"].clone();

    let (_, v, _) = a.call(Method::GET, "/api/auto", None).await;
    assert_eq!(situation(&v, "iphone-ld.apple.com"), "none", "passa normal hoje");
    assert_eq!(situation(&v, "ads.tracking.shop.com"), "auto");

    // Block and allow from the page: the row follows right away.
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "iphone-ld.apple.com"}))).await;
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "allow", "domain": "ads.tracking.shop.com"}))).await;
    a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["ads.other.com"]}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/auto", None).await;
    assert_eq!(situation(&v, "iphone-ld.apple.com"), "manual_block");
    assert_eq!(situation(&v, "ads.tracking.shop.com"), "manual_allow");
    assert_eq!(situation(&v, "ads.other.com"), "ai_block");

    // A rule of the user beats the AI.
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "allow", "domain": "ads.other.com"}))).await;
    let (_, v, _) = a.call(Method::GET, "/api/auto", None).await;
    assert_eq!(situation(&v, "ads.other.com"), "manual_allow");
}

#[tokio::test]
async fn dismissing_a_domain_takes_it_off_the_automatico_list_and_leaves_it_unblocked() {
    let a = ready().await;
    let (_, mut s, _) = a.call(Method::GET, "/api/settings", None).await;
    s["auto"] = json!({"mode": "block", "threshold": 40});
    a.call(Method::PUT, "/api/settings", Some(s)).await;
    let now = addns::db::now_ms();
    a.api
        .app
        .db
        .call(move |c| {
            let ins = "INSERT INTO query_log (ts_ms, client, domain, qtype, action, reason, upstream, elapsed_us, cached) VALUES (?1, '192.168.0.5', ?2, 1, 'block', ?3, NULL, 1, 0)";
            for (d, s) in [("ads.tracking.shop.com", 65), ("ads.other.com", 45), ("ads.third.com", 45)] {
                c.execute(ins, rusqlite::params![now - 9000, d, format!(r#"{{"kind":"auto","score":{s}}}"#)])?;
            }
            Ok(())
        })
        .await
        .unwrap();
    assert!(matches!(a.api.app.engine.load().decide("ads.tracking.shop.com").reason, addns_core::engine::Reason::Auto { .. }));
    a.call(Method::POST, "/api/rules", Some(json!({"kind": "block", "domain": "ads.tracking.shop.com"}))).await;
    a.call(Method::POST, "/api/ai/review", Some(json!({"domains": ["ads.other.com"]}))).await;
    assert_eq!(a.api.app.ai.lookup("ads.other.com"), Some(true));

    for d in ["ads.tracking.shop.com", "ads.other.com"] {
        let (s, _, _) = a.call(Method::POST, "/api/auto/dismiss", Some(json!({"domain": d}))).await;
        assert_eq!(s, StatusCode::NO_CONTENT);
    }

    let (_, v, _) = a.call(Method::GET, "/api/auto", None).await;
    let domains: Vec<_> = v.as_array().unwrap().iter().map(|r| r["domain"].as_str().unwrap().to_string()).collect();
    assert_eq!(domains, ["ads.third.com"], "os dois saíram da lista");
    let engine = a.api.app.engine.load();
    assert_eq!(engine.decide("ads.tracking.shop.com").reason, addns_core::engine::Reason::None, "sem regra e sem Automático");
    assert_eq!(a.api.app.ai.lookup("ads.other.com"), None, "a IA esquece o bloqueio");
    let (_, rules, _) = a.call(Method::GET, "/api/rules", None).await;
    assert!(rules.as_array().unwrap().iter().all(|r| r["domain"] != "ads.tracking.shop.com"));
}
