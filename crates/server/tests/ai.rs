mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use addns::ai::{self, AiSettings, Category, Classified, Classifier, Reply, Source, Usage};
use addns::db::querylog::LogWriter;
use addns::i18n::Lang;
use addns::db::Db;
use addns::dns::run_dns;
use addns::state::{AppState, RuntimeSettings};
use addns_core::auto::{AutoConfig, AutoMode};
use addns_core::engine::{Engine, EngineInput};
use addns_core::lists::ParsedList;
use async_trait::async_trait;
use hickory_proto::rr::{RData, RecordType};
use serde_json::json;
use support::api::NoFwd;
use support::query_udp;

/// Answers from a fixed table; records every batch it was asked about.
struct FakeAi {
    answers: Vec<(&'static str, Category)>,
    asked: Arc<Mutex<Vec<Vec<String>>>>,
    calls: Arc<AtomicUsize>,
}

#[async_trait]
impl Classifier for FakeAi {
    async fn classify(&self, _model: &str, _key: &str, domains: &[String], _lang: Lang) -> anyhow::Result<Reply> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.asked.lock().unwrap().push(domains.to_vec());
        let verdicts = domains
            .iter()
            .filter_map(|d| self.answers.iter().find(|(n, _)| n == d).map(|(_, c)| Classified { domain: d.clone(), category: *c, reason: "motivo".into() }))
            .collect();
        Ok(Reply { verdicts, usage: Usage::default() })
    }
}

struct Setup {
    _dir: tempfile::TempDir,
    state: Arc<AppState>,
    asked: Arc<Mutex<Vec<Vec<String>>>>,
    calls: Arc<AtomicUsize>,
}

async fn setup(input: EngineInput, answers: Vec<(&'static str, Category)>) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("t.db")).await.unwrap();
    let log = LogWriter::spawn(db.clone(), 1000);
    let state = Arc::new(AppState::new(db, Box::new(NoFwd), RuntimeSettings::default(), log, dir.path().to_path_buf()));
    state.engine.store(Arc::new(Engine::build(input)));
    ai::save_settings(&state, AiSettings { enabled: true, api_key: "sk-test".into(), model: "gpt-6-luna".into() }).await.unwrap();
    let asked = Arc::new(Mutex::new(vec![]));
    let calls = Arc::new(AtomicUsize::new(0));
    state.ai.set_classifier(Box::new(FakeAi { answers, asked: asked.clone(), calls: calls.clone() }));
    Setup { _dir: dir, state, asked, calls }
}

fn auto_block() -> AutoConfig {
    AutoConfig { mode: AutoMode::Block, threshold: 40 }
}

// ---- request and response format (OpenAI Responses API) ----

#[test]
fn request_asks_for_strict_json_and_does_not_store() {
    let b = ai::request_body("gpt-6-luna", &["ads.x.com".into(), "push.apple.com".into()], Lang::Pt);
    assert_eq!(b["model"], "gpt-6-luna");
    assert_eq!(b["store"], false);
    assert_eq!(b["text"]["format"]["type"], "json_schema");
    assert_eq!(b["text"]["format"]["strict"], true);
    let user = b["input"][1]["content"].as_str().unwrap();
    assert!(user.contains("ads.x.com") && user.contains("push.apple.com"));
}

#[test]
fn the_reason_language_follows_the_install() {
    let system = |l| ai::request_body("gpt-6-luna", &["ads.x.com".into()], l)["input"][0]["content"].as_str().unwrap().to_string();
    assert!(system(Lang::Pt).contains("português"));
    assert!(system(Lang::En).contains("English"));
    assert!(system(Lang::Es).contains("español"));
}

#[test]
fn response_text_is_parsed_into_verdicts() {
    let text = json!({"verdicts": [
        {"domain": "ads.x.com", "category": "ad", "reason": "Servidor de anúncios"},
        {"domain": "push.apple.com", "category": "normal", "reason": "Notificações do iPhone"}
    ]})
    .to_string();
    let body = json!({"status": "completed", "output": [
        {"type": "reasoning", "summary": []},
        {"type": "message", "content": [{"type": "output_text", "text": text}]}
    ]});
    let v = ai::parse_response(&body).unwrap().verdicts;
    assert_eq!(v.len(), 2);
    assert_eq!(v[0], Classified { domain: "ads.x.com".into(), category: Category::Ad, reason: "Servidor de anúncios".into() });
    assert_eq!(v[1].category, Category::Normal);
}

#[test]
fn response_usage_is_read() {
    let text = json!({"verdicts": []}).to_string();
    let body = json!({"status": "completed",
        "output": [{"type": "message", "content": [{"type": "output_text", "text": text}]}],
        "usage": {"input_tokens": 1200, "input_tokens_details": {"cached_tokens": 200}, "output_tokens": 300, "total_tokens": 1500}});
    assert_eq!(ai::parse_response(&body).unwrap().usage, Usage { input: 1200, cached: 200, output: 300 });
    // no usage in the reply: zero, not an error
    let bare = json!({"status": "completed", "output": [{"type": "message", "content": [{"type": "output_text", "text": text}]}]});
    assert_eq!(ai::parse_response(&bare).unwrap().usage, Usage::default());
}

#[test]
fn cost_follows_the_price_of_the_model() {
    let close = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
    // gpt-6-luna: US$ 0,10 entrada, 0,01 entrada em cache, 0,50 saída, por milhão
    assert!(close(ai::cost_usd("gpt-6-luna", &Usage { input: 1_000_000, cached: 0, output: 1_000_000 }), 0.60));
    assert!(close(ai::cost_usd("gpt-6-luna", &Usage { input: 1_000_000, cached: 1_000_000, output: 0 }), 0.01));
    assert!(close(ai::cost_usd("gpt-6-luna-2026-12-01", &Usage { input: 1_000_000, cached: 0, output: 0 }), 0.10), "versão com data");
    assert!(close(ai::cost_usd("gpt-6.1-terra", &Usage { input: 0, cached: 0, output: 2_000_000 }), 10.0));
    assert_eq!(ai::cost_usd("modelo-que-nao-existe", &Usage { input: 10, cached: 0, output: 10 }), None);
}

#[test]
fn refusal_and_incomplete_are_errors() {
    let refusal = json!({"status": "completed", "output": [{"type": "message", "content": [{"type": "refusal", "refusal": "não"}]}]});
    assert!(ai::parse_response(&refusal).is_err());
    let cut = json!({"status": "incomplete", "incomplete_details": {"reason": "max_output_tokens"}, "output": []});
    assert!(ai::parse_response(&cut).is_err());
}

#[test]
fn which_categories_block() {
    for c in [Category::Ad, Category::Tracker, Category::Malware] {
        assert!(ai::blocks(c, Source::Auto) && ai::blocks(c, Source::Recording));
    }
    assert!(!ai::blocks(Category::Normal, Source::Auto));
    // Unsure: what the Automático blocked stays blocked; a recording never blocks on a guess.
    assert!(ai::blocks(Category::Unsure, Source::Auto));
    assert!(!ai::blocks(Category::Unsure, Source::Recording));
}

#[test]
fn model_list_keeps_text_models_only() {
    let ids = ["gpt-6-luna", "gpt-image-2.6-flare", "gpt-realtime-2.1-mini", "text-embedding-3-small", "gpt-6.2-sol", "whisper-1", "gpt-4o-mini-tts", "gpt-6.3-astra"];
    let body = json!({"data": ids.iter().map(|i| json!({"id": i})).collect::<Vec<_>>()});
    assert_eq!(ai::parse_models(&body), vec!["gpt-6-luna", "gpt-6.2-sol", "gpt-6.3-astra"]);
}

// ---- review ----

#[tokio::test]
async fn review_skips_rules_lists_and_known_domains() {
    let list = ParsedList { block: vec!["listed.com".into()], allow: vec![], ignored: 0 };
    let input = EngineInput { lists: vec![(1, list)], manual_allow: vec!["mine.com".into()], manual_block: vec!["bad.com".into()], ..Default::default() };
    let s = setup(input, vec![("ads.new.com", Category::Ad), ("cdn.new.com", Category::Normal)]).await;

    let doms = ["ads.new.com", "listed.com", "mine.com", "bad.com", "cdn.new.com", "ads.new.com"].map(String::from).to_vec();
    let v = ai::review(&s.state, doms.clone(), Source::Recording).await.unwrap();
    assert_eq!(*s.asked.lock().unwrap(), vec![vec!["ads.new.com".to_string(), "cdn.new.com".to_string()]]);
    assert_eq!(v.len(), 2);
    assert!(v.iter().any(|x| x.domain == "ads.new.com" && x.block));
    assert!(v.iter().any(|x| x.domain == "cdn.new.com" && !x.block));

    // Asked again: nothing new goes to the AI, the saved verdicts come back.
    let again = ai::review(&s.state, doms, Source::Recording).await.unwrap();
    assert_eq!(s.calls.load(Ordering::SeqCst), 1);
    assert_eq!(again.len(), 2);
}

#[tokio::test]
async fn verdicts_survive_a_restart() {
    let s = setup(EngineInput::default(), vec![("ads.new.com", Category::Ad)]).await;
    ai::review(&s.state, vec!["ads.new.com".into()], Source::Recording).await.unwrap();

    let log = LogWriter::spawn(s.state.db.clone(), 10);
    let fresh = AppState::new(s.state.db.clone(), Box::new(NoFwd), RuntimeSettings::default(), log, s._dir.path().to_path_buf());
    assert_eq!(fresh.ai.lookup("ads.new.com"), None);
    ai::load(&fresh).await.unwrap();
    assert_eq!(fresh.ai.lookup("ads.new.com"), Some(true));
    assert!(fresh.ai.settings().enabled, "a chave e o modelo também voltam");
}

#[tokio::test]
async fn review_needs_a_key() {
    let s = setup(EngineInput::default(), vec![]).await;
    s.state.ai.set_settings(AiSettings { enabled: true, api_key: String::new(), model: "gpt-6-luna".into() });
    assert!(ai::review(&s.state, vec!["x.com".into()], Source::Recording).await.is_err());
    assert_eq!(s.calls.load(Ordering::SeqCst), 0);
}

// ---- DNS ----

fn first_ip(m: &hickory_proto::op::Message) -> String {
    match &m.answers[0].data {
        RData::A(a) => a.0.to_string(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn auto_block_is_queued_and_the_ai_can_release_it() {
    let input = EngineInput { auto: auto_block(), ..Default::default() };
    let s = setup(input, vec![("ads.tracking.shop.com", Category::Normal)]).await;
    let addr = run_dns(s.state.clone(), &["127.0.0.1:0".parse().unwrap()]).await.unwrap()[0];
    let mut rx = s.state.log.subscribe();

    // Before the verdict: the Automático blocks and the domain waits in line.
    let r = query_udp(addr, "ads.tracking.shop.com.", RecordType::A).await;
    assert_eq!(first_ip(&r), "0.0.0.0");
    assert_eq!(rx.recv().await.unwrap().reason, addns_core::engine::Reason::Auto { score: 65 });
    assert_eq!(s.state.ai.take_pending(10), vec!["ads.tracking.shop.com".to_string()]);

    ai::review(&s.state, vec!["ads.tracking.shop.com".into()], Source::Auto).await.unwrap();
    let r = query_udp(addr, "ads.tracking.shop.com.", RecordType::A).await;
    assert_eq!(r.metadata.response_code, hickory_proto::op::ResponseCode::ServFail, "liberado: vai para o DNS de saída (falso aqui)");
    assert_eq!(rx.recv().await.unwrap().reason, addns_core::engine::Reason::AiAllow);
    assert!(s.state.ai.take_pending(10).is_empty(), "com veredito não entra na fila de novo");
}

#[tokio::test]
async fn ai_block_from_a_recording_blocks_but_lists_and_rules_win() {
    let input = EngineInput { manual_allow: vec!["ok.mine.com".into()], ..Default::default() };
    let s = setup(input, vec![("pixel.shop.com", Category::Tracker)]).await;
    let addr = run_dns(s.state.clone(), &["127.0.0.1:0".parse().unwrap()]).await.unwrap()[0];
    ai::review(&s.state, vec!["pixel.shop.com".into()], Source::Recording).await.unwrap();
    let mut rx = s.state.log.subscribe();
    let r = query_udp(addr, "pixel.shop.com.", RecordType::A).await;
    assert_eq!(first_ip(&r), "0.0.0.0");
    assert_eq!(rx.recv().await.unwrap().reason, addns_core::engine::Reason::AiBlock);
    // A rule of the user is never analyzed nor overridden.
    query_udp(addr, "ok.mine.com.", RecordType::A).await;
    assert_eq!(rx.recv().await.unwrap().reason, addns_core::engine::Reason::ManualAllow);
}

#[tokio::test]
async fn nothing_is_queued_while_the_ai_is_off() {
    let input = EngineInput { auto: auto_block(), ..Default::default() };
    let s = setup(input, vec![]).await;
    s.state.ai.set_settings(AiSettings { enabled: false, api_key: "sk-test".into(), model: "gpt-6-luna".into() });
    let addr = run_dns(s.state.clone(), &["127.0.0.1:0".parse().unwrap()]).await.unwrap()[0];
    query_udp(addr, "ads.tracking.shop.com.", RecordType::A).await;
    assert!(s.state.ai.take_pending(10).is_empty());
}
