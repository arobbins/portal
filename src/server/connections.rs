#[cfg(test)]
mod tests;

use std::convert::Infallible;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::extract::connect_info::IntoMakeServiceWithConnectInfo;
use axum::response::Response;
use axum::serve::Listener;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::server::conn::auto::Builder;
use hyper_util::server::graceful::{GracefulShutdown, Watcher};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore};
use tower::{Service, ServiceExt};

pub struct Limits {
    pub header_read_timeout: Duration,
    pub max_connections: usize,
}

pub const LIMITS: Limits = Limits {
    header_read_timeout: Duration::from_secs(65),
    max_connections: 4096,
};

struct Accepted {
    stream: TcpStream,
    remote_addr: SocketAddr,
    slot: OwnedSemaphorePermit,
}

pub async fn serve<S>(
    mut listener: TcpListener,
    mut make_service: IntoMakeServiceWithConnectInfo<S, SocketAddr>,
    limits: Limits,
    stop: impl Future<Output = ()>,
) where
    S: Service<Request, Response = Response, Error = Infallible> + Clone + Send + 'static,
    S::Future: Send,
{
    let graceful = GracefulShutdown::new();
    let slots = Arc::new(Semaphore::new(limits.max_connections));
    let mut stop = pin!(stop);
    loop {
        let accepted = tokio::select! {
            accepted = accept(&mut listener, &slots) => accepted,
            () = &mut stop => break,
        };
        let Some(accepted) = accepted else { break };
        let Ok(service) = make_service.call(accepted.remote_addr).await;
        let watcher = graceful.watcher();
        tokio::spawn(connection(
            accepted,
            service,
            watcher,
            limits.header_read_timeout,
        ));
    }
    drop(listener);
    graceful.shutdown().await;
}

async fn accept(listener: &mut TcpListener, slots: &Arc<Semaphore>) -> Option<Accepted> {
    let slot = Arc::clone(slots).acquire_owned().await.ok()?;
    let (stream, remote_addr) = Listener::accept(listener).await;
    Some(Accepted {
        stream,
        remote_addr,
        slot,
    })
}

async fn connection<S>(
    accepted: Accepted,
    service: S,
    watcher: Watcher,
    header_read_timeout: Duration,
) where
    S: Service<Request, Response = Response, Error = Infallible> + Clone + Send + 'static,
    S::Future: Send,
{
    let requested = Arc::new(Notify::new());
    let on_request = Arc::clone(&requested);
    let service = service_fn(move |request: Request<Incoming>| {
        on_request.notify_one();
        service.clone().oneshot(request.map(Body::new))
    });

    let mut builder = Builder::new(TokioExecutor::new());
    builder
        .http1()
        .timer(TokioTimer::new())
        .header_read_timeout(header_read_timeout);
    builder.http2().enable_connect_protocol();
    let io = TokioIo::new(accepted.stream);
    let served = watcher.watch(builder.serve_connection_with_upgrades(io, service));

    tokio::select! {
        result = served => {
            if let Err(e) = result {
                tracing::debug!("connection from {} ended: {e}", accepted.remote_addr);
            }
        }
        () = silent_for(&requested, header_read_timeout) => {}
    }
    drop(accepted.slot);
}

async fn silent_for(requested: &Notify, limit: Duration) {
    if tokio::time::timeout(limit, requested.notified())
        .await
        .is_ok()
    {
        std::future::pending::<()>().await;
    }
}
