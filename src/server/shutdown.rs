use std::future::Future;
use std::time::Duration;

use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;
use tokio::task::JoinSet;

pub const GRACE: Duration = Duration::from_secs(30);

pub fn listen() -> (watch::Sender<bool>, watch::Receiver<bool>) {
    let (stop, stopping) = watch::channel(false);
    let on_signal = stop.clone();
    tokio::spawn(async move {
        signalled().await;
        tracing::info!("shutting down: finishing requests and jobs in progress");
        on_signal.send_replace(true);
    });
    (stop, stopping)
}

pub async fn stop_workers_after(
    served: impl Future<Output = std::io::Result<()>>,
    stop: &watch::Sender<bool>,
    workers: JoinSet<()>,
) {
    if let Err(e) = served.await {
        tracing::error!("server stopped: {e}");
    }
    stop.send_replace(true);
    workers.join_all().await;
}

pub async fn requested(mut stopping: watch::Receiver<bool>) {
    if stopping.wait_for(|stop| *stop).await.is_err() {
        tracing::error!("the shutdown listener stopped; shutting down");
    }
}

pub async fn drain(stopping: watch::Receiver<bool>, grace: Duration, work: impl Future) {
    tokio::pin!(work);
    tokio::select! {
        _ = &mut work => return,
        () = requested(stopping) => {}
    }
    if tokio::time::timeout(grace, work).await.is_err() {
        tracing::warn!("still busy {grace:?} after the shutdown signal; stopping anyway");
    }
}

async fn signalled() {
    let mut terminate = match signal(SignalKind::terminate()) {
        Ok(terminate) => terminate,
        Err(e) => {
            tracing::error!("could not listen for SIGTERM: {e}");
            return std::future::pending().await;
        }
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn work_that_outlasts_the_grace_period_is_cut_off_after_the_signal() {
        let (stop, stopping) = watch::channel(false);
        let started = tokio::time::Instant::now();
        let endless = std::future::pending::<()>();

        let signal = async {
            tokio::time::sleep(Duration::from_secs(100)).await;
            stop.send_replace(true);
        };
        tokio::join!(signal, drain(stopping, GRACE, endless));

        assert_eq!(started.elapsed(), Duration::from_secs(100) + GRACE);
    }

    #[tokio::test(start_paused = true)]
    async fn work_that_finishes_ends_the_wait_at_once() {
        let (_stop, stopping) = watch::channel(false);
        let started = tokio::time::Instant::now();

        drain(stopping, GRACE, tokio::time::sleep(Duration::from_secs(5))).await;

        assert_eq!(started.elapsed(), Duration::from_secs(5));
    }

    #[tokio::test]
    async fn a_server_that_stops_by_itself_stops_the_workers_too() {
        let (stop, stopping) = watch::channel(false);
        let mut workers = JoinSet::new();
        workers.spawn(requested(stopping));
        let crashed = async { Err(std::io::Error::other("the listener closed")) };

        stop_workers_after(crashed, &stop, workers).await;

        assert!(*stop.borrow());
    }
}
