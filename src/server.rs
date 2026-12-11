#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "startup stops with a clear message when the server cannot start"
)]

#[cfg(test)]
mod api_problem_tests;
mod cleanup;
mod connections;
#[cfg(test)]
mod mcp_client_tests;
#[cfg(test)]
mod mcp_tests;
pub mod migrations;
#[cfg(test)]
mod oauth_tests;
#[cfg(test)]
mod request_id_tests;
mod request_log;
pub mod router;
mod security_headers;
mod shutdown;
#[cfg(test)]
mod skill_tests;
#[cfg(test)]
mod test_tokens;
#[cfg(test)]
mod tests;
pub mod tools;

use std::net::SocketAddr;
use std::time::Duration;

use axum::{ServiceExt, extract::Request, middleware};
use listenfd::ListenFd;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use topcoat::asset::AssetBundle;
use tower::Layer;
use tower_http::normalize_path::NormalizePathLayer;
use tower_sessions::SessionManagerLayer;
use tower_sessions::cookie::SameSite;
use tower_sessions_sqlx_store::PostgresStore;

use crate::auth::actions::{EmailChangeJob, PasswordResetJob, RegistrationJob};
use crate::auth::links::SendLinkEmail;
use crate::auth::session::session_expiry;
use crate::billing::jobs::{CancelStripeSubscription, UpdateStripeCustomerEmail};
use crate::config::{Config, database_url};
use crate::env::App;
use crate::jobs::{Handler, Worker};
use crate::mail::SendEmail;
use crate::passkeys::webauthn::relying_party;
use crate::web::run_to_completion;
use cleanup::CleanupJob;

use router::request_deadline;
pub use router::router;

const DATABASE_WAIT: Duration = Duration::from_secs(5);

pub async fn serve() {
    let (app, sessions) = start().await;
    let (stop, stopping) = shutdown::listen();
    let workers = worker(&app).spawn(app.config.job_workers, stopping.clone());

    let bind_address = app.config.bind_address.clone();
    let session_layer = session_layer(&app.config, sessions);
    let http = router(app, load_assets())
        .layer(session_layer)
        .layer(middleware::from_fn(run_to_completion))
        .layer(request_deadline());
    let http = NormalizePathLayer::trim_trailing_slash().layer(http);

    let listener = listener(&bind_address).await;
    topcoat::dev::notify_ready(listener.local_addr().ok()).await;
    let service = ServiceExt::<Request>::into_make_service_with_connect_info::<SocketAddr>(http);
    let stopped = shutdown::requested(stopping.clone());
    let served = async {
        connections::serve(listener, service, connections::LIMITS, stopped).await;
        Ok(())
    };
    let finished = shutdown::stop_workers_after(served, &stop, workers);
    shutdown::drain(stopping, shutdown::GRACE, finished).await;
}

pub async fn work() {
    let (app, _) = start().await;
    let count = app.config.job_workers.max(1);
    tracing::info!("running {count} job worker(s) without the web server");
    let (_stop, stopping) = shutdown::listen();
    let workers = worker(&app).spawn(count, stopping.clone());
    shutdown::drain(stopping, shutdown::GRACE, workers.join_all()).await;
}

fn job_handlers() -> Vec<Handler> {
    vec![
        Handler::of::<SendEmail>(),
        Handler::of::<SendLinkEmail>(),
        Handler::of::<PasswordResetJob>(),
        Handler::of::<RegistrationJob>(),
        Handler::of::<EmailChangeJob>(),
        Handler::of::<CleanupJob>(),
        Handler::of::<CancelStripeSubscription>(),
        Handler::of::<UpdateStripeCustomerEmail>(),
    ]
}

fn worker(app: &App) -> Worker {
    Worker::new(app.clone(), job_handlers())
}

async fn start() -> (App, PostgresStore) {
    tools::register();
    let config = load_config();
    let db = PgPoolOptions::new()
        .max_connections(config.database_connections)
        .acquire_timeout(DATABASE_WAIT)
        .connect(&database_url())
        .await
        .expect("could not connect to DATABASE_URL");
    let sessions = PostgresStore::new(db.clone());
    sessions
        .migrate()
        .await
        .expect("could not create the session table");

    (build_app(db, config), sessions)
}

fn load_config() -> Config {
    let config = Config::from_env().unwrap_or_else(|problems| {
        eprintln!("Invalid configuration:\n  - {}", problems.join("\n  - "));
        std::process::exit(1);
    });
    if config.local_tunnel {
        tracing::warn!(
            origin = config.origin(),
            "LOCAL_TUNNEL=1: local-only settings (log or file mail, relaxed rate limits, topcoat dev) are on for this public address; never set it in production"
        );
    }
    config
}

fn build_app(db: PgPool, config: Config) -> App {
    let webauthn = relying_party(&config);
    App::new(db, config, webauthn)
}

#[cfg(test)]
impl App {
    pub fn for_tests(db: PgPool) -> Self {
        build_app(db, Config::for_tests())
    }
}

fn load_assets() -> AssetBundle {
    AssetBundle::load()
        .expect("missing Topcoat asset bundle: run `topcoat dev` or `topcoat asset bundle`")
}

fn session_layer(config: &Config, sessions: PostgresStore) -> SessionManagerLayer<PostgresStore> {
    SessionManagerLayer::new(sessions)
        .with_secure(config.is_https())
        .with_http_only(true)
        .with_same_site(SameSite::Lax)
        .with_expiry(session_expiry())
}

async fn listener(bind_address: &str) -> TcpListener {
    let inherited = ListenFd::from_env()
        .take_tcp_listener(0)
        .expect("could not read the inherited socket");
    let listener = match inherited {
        Some(listener) => {
            listener
                .set_nonblocking(true)
                .expect("could not configure the inherited socket");
            TcpListener::from_std(listener).expect("could not use the inherited socket")
        }
        None => TcpListener::bind(bind_address)
            .await
            .unwrap_or_else(|e| panic!("could not listen on {bind_address}: {e}")),
    };
    tracing::debug!("listening on {:?}", listener.local_addr());
    listener
}
