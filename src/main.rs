use qxv_chat::app;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8082".to_string());
    let listener = TcpListener::bind(&addr).await?;
    println!("qxv-chat listening on {}", addr);
    axum::serve(listener, app()).await?;
    Ok(())
}
