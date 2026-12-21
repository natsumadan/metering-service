use axum::{Router, routing::post};

use crate::state::AppState;

pub mod contracts;
pub mod domain;
pub mod repository;
pub mod routes;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/check", post(routes::check))
        .route("/reserve", post(routes::reserve))
        .route("/settle", post(routes::settle))
        .route("/release", post(routes::release))
}
