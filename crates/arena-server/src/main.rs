//! Точка запуска: открывает базу, запускает фоновые задачи и обслуживает веб-приложение.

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
    let db = std::env::var_os("ARENA_DB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| ".arena-data/arena.sqlite3".into());
    let password = std::env::var("ARENA_ADMIN_PASSWORD").ok();
    let secure = std::env::var("ARENA_ADMIN_SECURE_COOKIE").as_deref() == Ok("1");
    let public = std::env::var("ARENA_PUBLIC_URL").ok();
    let admin = Arc::new(
        arena_server::AdminStore::open(Some(&db), password.as_deref(), secure)?
            .with_public_origin(public.as_deref())?,
    );
    // Background Worker: отдельная задача Tokio обслуживает таймер и игровые шаги.
    tokio::spawn(admin.clone().run_contests());
    let mut app = arena_server::router(admin);
    let web = std::path::PathBuf::from("web/dist");
    if web.join("index.html").is_file() {
        use axum::routing::get_service;
        use tower_http::services::{ServeDir, ServeFile};
        let page = get_service(ServeFile::new(web.join("index.html"))).layer(
            axum::middleware::map_response(|mut response: axum::response::Response| async move {
                response.headers_mut().insert(
                    axum::http::header::CACHE_CONTROL,
                    axum::http::HeaderValue::from_static("no-cache, must-revalidate"),
                );
                response
            }),
        );
        app = app.nest_service("/assets", ServeDir::new(web.join("assets")));
        for path in [
            "/",
            "/training",
            "/demo",
            "/textbook",
            "/textbook/",
            "/join",
            "/join/{id}",
            "/display/{id}",
            "/admin",
            "/admin/live/{id}",
        ] {
            app = app.route(path, page.clone());
        }
    } else {
        println!("web/dist отсутствует. Собери клиент командой npm run build --prefix web.");
    }
    if let Some(url) = public {
        println!("Адрес для школьников: {url}");
    }
    axum::serve(listener, app).await?;
    Ok(())
}
