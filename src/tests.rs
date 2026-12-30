//! Tools against a fake Warracker that mimics the behaviour read from its source.

use rmcp::handler::server::wrapper::Parameters as P;
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::client::Config;
use crate::server::*;

fn record() -> Value {
    json!({
        "id": 1, "product_name": "Pralka", "vendor": "Sklep", "purchase_date": "2026-01-10",
        "expiration_date": "2099-01-10", "warranty_duration_years": 2, "warranty_duration_months": 0,
        "warranty_duration_days": 0, "is_lifetime": false, "serial_numbers": ["SN1"],
        "tags": [{"id": 7, "name": "dom"}], "purchase_price": 1999.0, "currency": "PLN", "notes": "abc"
    })
}

async fn setup() -> (MockServer, Warracker, std::path::PathBuf) {
    let api = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/auth/login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"token": "fresh"})))
        .mount(&api)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/warranties"))
        .and(header("authorization", "Bearer fresh"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([record()])))
        .mount(&api)
        .await;
    Mock::given(header("authorization", "Bearer fresh"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
        .mount(&api)
        .await;
    let dir = std::env::temp_dir().join(format!("wmcp-{}-{}", std::process::id(), api.address().port()));
    std::fs::create_dir_all(&dir).unwrap();
    let server = Warracker::new(Config {
        url: api.uri(),
        username: "u".into(),
        password: Some("test-only".into()),
        files_dir: Some(dir.clone()),
        ..Default::default()
    });
    (api, server, dir)
}

async fn last_body(api: &MockServer) -> String {
    let requests = api.received_requests().await.unwrap();
    String::from_utf8_lossy(&requests.last().unwrap().body).into_owned()
}

fn has(body: &str, name: &str, value: &str) -> bool {
    body.contains(&format!("name=\"{name}\"\r\n\r\n{value}\r\n"))
}

#[tokio::test]
async fn update_keeps_tags_serials_and_duration() {
    let (api, w, _) = setup().await;
    let fields = Fields { vendor: Some("Inny".into()), ..Default::default() };
    w.update_warranty(P(UpdateParams { warranty_id: 1, fields, ..Default::default() })).await.unwrap();
    let body = last_body(&api).await;
    for (name, value) in [
        ("vendor", "Inny"),
        ("serial_numbers[]", "SN1"),
        ("tag_ids", "[7]"),
        ("warranty_duration_years", "2"),
        ("notes", "abc"),
        ("product_name", "Pralka"),
    ] {
        assert!(has(&body, name, value), "{name}");
    }
    assert!(!body.contains("name=\"invoice_url\""));
}

#[tokio::test]
async fn add_sends_files_and_lists() {
    let (api, w, dir) = setup().await;
    std::fs::write(dir.join("f.pdf"), b"%PDF").unwrap();
    let fields = Fields {
        product_name: Some("TV".into()),
        purchase_date: Some("2026-12-01".into()),
        warranty_years: Some(2),
        serial_numbers: Some(vec!["A".into(), "B".into()]),
        invoice_file: Some("f.pdf".into()),
        ..Default::default()
    };
    w.add_warranty(P(fields)).await.unwrap();
    let body = last_body(&api).await;
    assert_eq!(body.matches("name=\"serial_numbers[]\"").count(), 2);
    assert!(body.contains("name=\"invoice\"; filename=\"f.pdf\""));
}

#[tokio::test]
async fn files_only_from_the_allowed_directory() {
    let (_api, w, _) = setup().await;
    for bad in ["../secret", "/etc/hosts", "missing.pdf"] {
        assert!(w.scan_invoice(P(ScanParams { invoice_file: bad.into() })).await.is_err(), "{bad}");
    }
}

#[tokio::test]
async fn delete_needs_the_exact_name() {
    let (api, w, _) = setup().await;
    let wrong = DeleteWarrantyParams { warranty_id: 1, confirm_product_name: "Lodówka".into() };
    assert!(w.delete_warranty(P(wrong)).await.is_err());
    assert!(api.received_requests().await.unwrap().iter().all(|r| r.method.as_str() != "DELETE"));
}

#[tokio::test]
async fn filters() {
    let (_api, w, _) = setup().await;
    let count = async |p: ListParams| -> usize {
        serde_json::from_str::<Vec<Value>>(&w.list_warranties(P(p)).await.unwrap()).unwrap().len()
    };
    assert_eq!(count(ListParams { search: "sn1".into(), ..Default::default() }).await, 1);
    assert_eq!(count(ListParams { tag: "DOM".into(), ..Default::default() }).await, 1);
    assert_eq!(count(ListParams { status: StatusFilter::Expired, ..Default::default() }).await, 0);
    assert_eq!(count(ListParams { search: "xyz".into(), ..Default::default() }).await, 0);
}

#[tokio::test]
async fn export_saves_and_never_overwrites() {
    let (_api, w, _) = setup().await;
    let export = || ExportParams { warranty_id: 1, format: ExportFormat::Csv };
    assert!(w.export_warranty(P(export())).await.is_ok());
    assert!(w.export_warranty(P(export())).await.is_err());
}

#[tokio::test]
async fn download_needs_a_stored_file() {
    let (_api, w, _) = setup().await;
    assert!(w.download_file(P(DownloadParams { warranty_id: 1, kind: FileKind::Invoice })).await.is_err());
}

#[tokio::test]
async fn expired_token_logs_in_again() {
    let (api, w, _) = setup().await;
    api.reset().await;
    Mock::given(path("/api/auth/login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"token": "t"})))
        .expect(2)
        .mount(&api)
        .await;
    Mock::given(path("/api/tags"))
        .respond_with(ResponseTemplate::new(401))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&api)
        .await;
    Mock::given(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .mount(&api)
        .await;
    assert_eq!(w.list_tags().await.unwrap(), "[]");
}

#[tokio::test]
async fn http_mode_needs_the_token_and_keeps_files_inside() {
    let dir = std::env::temp_dir().join(format!("wmcp-http-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _ = std::fs::remove_file(dir.join("a.txt"));
    let config = Config { files_dir: Some(dir), ..Default::default() };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let app = crate::http::router(config, "0123456789abcdef".into());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let http = reqwest::Client::new();
    let file = format!("{base}/files/a.txt");
    let auth = |r: reqwest::RequestBuilder| r.bearer_auth("0123456789abcdef");

    assert_eq!(http.get(format!("{base}/health")).send().await.unwrap().status(), 200);
    assert_eq!(http.put(&file).body("x").send().await.unwrap().status(), 401);
    assert_eq!(http.post(format!("{base}/mcp")).bearer_auth("wrong").send().await.unwrap().status(), 401);
    assert_eq!(auth(http.put(&file)).body("hello").send().await.unwrap().status(), 201);
    assert_eq!(auth(http.put(&file)).body("other").send().await.unwrap().status(), 409);
    assert_eq!(auth(http.get(&file)).send().await.unwrap().text().await.unwrap(), "hello");
    let outside = auth(http.get(format!("{base}/files/..%2F..%2Fetc%2Fpasswd"))).send().await.unwrap();
    assert_eq!(outside.status(), 400);
    let tools = auth(http.post(format!("{base}/mcp")))
        .header("accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        .send()
        .await
        .unwrap();
    assert!(tools.text().await.unwrap().contains("add_warranty"));
}
