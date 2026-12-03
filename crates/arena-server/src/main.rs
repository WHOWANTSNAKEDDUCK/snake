use std::{net::SocketAddr, sync::Arc};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let address: SocketAddr = match (arguments.next().as_deref(), arguments.next()) {
        (None, None) => "127.0.0.1:3000".parse()?,
        (Some("--bind"), Some(address)) => address.parse()?,
        _ => return Err("Использование: arena-server [--bind IP:PORT]".into()),
    };
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("Rust Arena server: http://{}", listener.local_addr()?);
    let state: Arc<arena_server::ServerState> = Arc::default();
    tokio::spawn(arena_server::cleanup_task(state.clone()));
    axum::serve(listener, arena_server::router(state)).await?;
    Ok(())
}
