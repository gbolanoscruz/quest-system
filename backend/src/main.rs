use quest_system_backend::{AppState, build_router, run_migrations};
use sqlx::postgres::PgPoolOptions;
use std::net::SocketAddr;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "quest_system_backend=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let jwt_secret = match std::env::var("JWT_SECRET") {
        Ok(secret) if secret.len() >= 32 => secret,
        Ok(_) => {
            panic!("JWT_SECRET must be at least 32 characters long");
        }
        Err(_) => {
            tracing::warn!(
                "JWT_SECRET not set; using local development secret (do not use in production)"
            );
            "quest-system-local-dev-secret-change-me-32chars".to_string()
        }
    };

    let db = match std::env::var("DATABASE_URL") {
        Ok(database_url) if !database_url.trim().is_empty() => {
            let pool = PgPoolOptions::new()
                .max_connections(5)
                .connect(&database_url)
                .await
                .expect("failed to connect to PostgreSQL");

            run_migrations(&pool)
                .await
                .expect("failed to run SQLx migrations");

            tracing::info!("PostgreSQL connected and migrations applied");
            Some(pool)
        }
        _ => {
            tracing::warn!("DATABASE_URL not set; starting without database connection");
            None
        }
    };

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let app = build_router(AppState { db, jwt_secret });

    tracing::info!("Quest System backend listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");

    axum::serve(listener, app).await.expect("server error");
}
