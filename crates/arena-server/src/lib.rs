//! HTTP и WebSocket для учебных соревнований.
use std::sync::Arc;

use axum::{Router, routing::get};

mod admin;
mod demo;
mod training;
mod view;

pub use admin::{AdminStore, Error as AdminError};

use view::{arena_view, position};

/// Создаёт маршруты с административным хранилищем.
pub fn router(admin: Arc<AdminStore>) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .nest(
            "/api/training",
            training::router(training::Sessions::default()),
        )
        .nest("/api/demo", demo::router())
        .nest("/api/admin", admin::router(admin.clone()))
        .nest("/api/contest", admin::live::router(admin))
}
