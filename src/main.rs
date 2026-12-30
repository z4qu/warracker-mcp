mod client;
mod http;
mod server;
#[cfg(test)]
mod tests;

use rmcp::{ServiceExt, transport::stdio};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = client::Config::from_env();
    let Some(address) = std::env::var("MCP_HTTP_ADDR").ok().filter(|a| !a.is_empty()) else {
        server::Warracker::new(config).serve(stdio()).await?.waiting().await?;
        return Ok(());
    };
    let token = std::env::var("MCP_AUTH_TOKEN").unwrap_or_default();
    if token.len() < 16 {
        return Err("HTTP mode needs MCP_AUTH_TOKEN with at least 16 characters".into());
    }
    let listener = tokio::net::TcpListener::bind(&address).await?;
    eprintln!("warracker-mcp listening on {address}");
    axum::serve(listener, http::router(config, token)).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

async fn shutdown() {
    use tokio::signal::unix::{SignalKind, signal};
    match signal(SignalKind::terminate()) {
        Ok(mut terminate) => {
            tokio::select! { _ = terminate.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        }
        Err(_) => {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}
