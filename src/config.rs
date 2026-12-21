use std::{env, net::SocketAddr};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing environment variable: {0}")]
    MissingVar(&'static str),
    #[error("invalid environment variable {key}: {detail}")]
    InvalidVar { key: &'static str, detail: String },
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub database_url: String,
    pub bind_addr: SocketAddr,
    pub cors_allowed_origin: String,
    pub sweeper_interval_secs: u64,
    pub default_reservation_ttl_secs: u64,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url =
            env::var("DATABASE_URL").map_err(|_| ConfigError::MissingVar("DATABASE_URL"))?;

        let bind_raw = env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
        let bind_addr: SocketAddr =
            bind_raw
                .parse()
                .map_err(|e: std::net::AddrParseError| ConfigError::InvalidVar {
                    key: "BIND_ADDR",
                    detail: e.to_string(),
                })?;

        let cors_allowed_origin =
            env::var("CORS_ALLOWED_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".to_string());

        let sweeper_interval_secs = parse_u64_env("SWEEPER_INTERVAL_SECS", 10)?;
        let default_reservation_ttl_secs = parse_u64_env("DEFAULT_RESERVATION_TTL_SECS", 60)?;

        Ok(Self {
            database_url,
            bind_addr,
            cors_allowed_origin,
            sweeper_interval_secs,
            default_reservation_ttl_secs,
        })
    }
}

fn parse_u64_env(key: &'static str, default: u64) -> Result<u64, ConfigError> {
    match env::var(key) {
        Ok(val) => val.parse::<u64>().map_err(|e| ConfigError::InvalidVar {
            key,
            detail: e.to_string(),
        }),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(env::VarError::NotUnicode(_)) => Err(ConfigError::InvalidVar {
            key,
            detail: "non-UTF8 value".to_string(),
        }),
    }
}
