//! HTTP mode: MCP on /mcp, plus file upload and download for remote agents.

use std::sync::Arc;

use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{StatusCode, header::AUTHORIZATION},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};

use crate::client::{Client, Config};
use crate::server::Warracker;

const MAX_UPLOAD: usize = 32 * 1024 * 1024;

pub fn router(config: Config, token: String) -> Router {
    let server = Warracker::new(config.clone());
    // No sessions, so nothing piles up in memory. The Host check guards unauthenticated
    // local servers; here every request needs the token.
    let mcp = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .disable_allowed_hosts(),
    );
    let expected: Arc<str> = format!("Bearer {token}").into();
    Router::new()
        .route("/files/{name}", get(download).put(upload))
        .with_state(Arc::new(Client::new(config)))
        .nest_service("/mcp", mcp)
        .layer(DefaultBodyLimit::max(MAX_UPLOAD))
        .layer(middleware::from_fn_with_state(expected, authorize))
        .route("/health", get(|| async { "ok" }))
}

async fn authorize(State(expected): State<Arc<str>>, request: Request, next: Next) -> Response {
    let given = request.headers().get(AUTHORIZATION).map(|v| v.as_bytes()).unwrap_or_default();
    let wanted = expected.as_bytes();
    // Compare every byte, so that timing does not reveal how much of the token matched.
    let equal = given.len() == wanted.len() && given.iter().zip(wanted).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if equal { next.run(request).await } else { StatusCode::UNAUTHORIZED.into_response() }
}

fn plain_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 200 && !name.starts_with('.') && !name.contains(['/', '\\', '\0'])
}

async fn upload(State(client): State<Arc<Client>>, Path(name): Path<String>, body: Bytes) -> Response {
    if !plain_name(&name) {
        return (StatusCode::BAD_REQUEST, "Use a plain file name").into_response();
    }
    match client.save(&name, &body) {
        Ok(_) => (StatusCode::CREATED, name).into_response(),
        Err(error) => (StatusCode::CONFLICT, error).into_response(),
    }
}

async fn download(State(client): State<Arc<Client>>, Path(name): Path<String>) -> Response {
    if !plain_name(&name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match client.open_upload("file", &name) {
        Ok(file) => file.bytes.into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
