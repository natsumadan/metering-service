mod config;
mod error;
mod modules;
mod openapi;
mod state;
use crate::modules::queries::routes as query_routes;
use crate::openapi::ApiDoc;
use axum::{Json, Router, routing::get};
use config::AppConfig;
use dotenvy::dotenv;
use error::AppError;
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use state::AppState;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = AppConfig::from_env()?;

    let pool = PgPoolOptions::new()
        .max_connections(20)
        .connect(&config.database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    let state = AppState::new(pool, config.clone());

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/health", get(health))
        .route("/hello", get(hello))
        .route(
            "/v1/queries/queue-summary",
            get(query_routes::queue_summary),
        )
        .route("/v1/queries/events", get(query_routes::list_events))
        .route(
            "/v1/queries/billing-batches",
            get(query_routes::list_billing_batches),
        )
        .nest_service("/ui", ServeDir::new("ui"))
        .nest("/v1/entitlements", modules::entitlements::router())
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", ApiDoc::openapi()))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state);
    let listener = TcpListener::bind(config.bind_addr).await?;
    tracing::info!("listening on {}", config.bind_addr);
    axum::serve(listener, app).await?;

    Ok(())
}

async fn health() -> Result<Json<Value>, AppError> {
    Ok(Json(json!({ "status": "ok" })))
}

async fn hello() -> Result<Json<Value>, AppError> {
    Ok(Json(json!({"message": "hellow How are you !!"})))
}
