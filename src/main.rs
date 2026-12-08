mod account;
mod action;
mod activity;
mod admin;
mod api;
mod api_problems;
mod api_tokens;
mod app;
mod assets;
mod auth;
mod billing;
mod components;
mod config;
mod data_export;
mod database_role;
mod deliverability;
mod devices;
mod email;
mod entitlement;
mod env;
mod feedback;
mod flash;
mod health;
mod ids;
mod jobs;
mod layout;
mod listing;
mod mail;
mod mcp;
mod oauth;
mod pages;
mod passkeys;
mod permission;
mod postmark;
mod preferences;
mod profile;
mod rate_limit;
mod routes;
mod scratch_databases;
mod secret;
mod seed;
mod server;
mod site;
mod sql_console;
#[cfg(test)]
mod state_machines;
mod stripe;
mod syntax;
mod terms;
mod theme;
mod time_zone;
mod two_factor;
mod user;
mod utils;
mod web;

use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use config::LogFormat;

enum Command {
    Serve,
    Work,
    Migrate,
    Seed,
    Sql,
    Admin,
    ScratchDatabases,
    DatabaseRole,
}

impl Command {
    fn from_args() -> Self {
        match std::env::args().nth(1).as_deref() {
            Some("work") => Self::Work,
            Some("migrate") => Self::Migrate,
            Some("seed") => Self::Seed,
            Some("sql") => Self::Sql,
            Some("admin") => Self::Admin,
            Some("scratch-databases") => Self::ScratchDatabases,
            Some("database-role") => Self::DatabaseRole,
            _ => Self::Serve,
        }
    }
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    init_tracing(LogFormat::from_env());

    match Command::from_args() {
        Command::Serve => server::serve().await,
        Command::Work => server::work().await,
        Command::Migrate => server::migrations::run(&config::database_url()).await,
        Command::Seed => seed::run(&config::database_url()).await,
        Command::Admin => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            admin::console::run(&config::database_url(), &args).await
        }
        Command::Sql => sql_console::run(&config::database_url(), std::env::args().nth(2)).await,
        Command::ScratchDatabases => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            scratch_databases::run(&config::database_url(), &args).await
        }
        Command::DatabaseRole => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            database_role::run(&config::database_url(), &args).await
        }
    }
}

fn init_tracing(format: LogFormat) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| format!("{}=info,tower_http=info", env!("CARGO_CRATE_NAME")).into());
    let registry = tracing_subscriber::registry().with(filter);
    match format {
        LogFormat::Text => registry.with(tracing_subscriber::fmt::layer()).init(),
        LogFormat::Json => registry
            .with(tracing_subscriber::fmt::layer().json())
            .init(),
    }
}
