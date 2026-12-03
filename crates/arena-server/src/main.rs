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
    let db = std::env::var_os("ARENA_DB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| ".arena-data/arena.sqlite3".into());
    let password = std::env::var("ARENA_ADMIN_PASSWORD").ok();
    let secure = std::env::var("ARENA_ADMIN_SECURE_COOKIE").as_deref() == Ok("1");
    let admin = Arc::new(arena_server::AdminStore::open(
        Some(&db),
        password.as_deref(),
        secure,
    )?);
    tokio::spawn(arena_server::cleanup_task(state.clone()));
    axum::serve(listener, arena_server::router_with_admin(state, admin)).await?;
    Ok(())
}
