use std::future::Future;
use std::pin::Pin;

use tokio::sync::OnceCell;
use topcoat::Result;

use crate::entitlement::Features;

type Load = Box<dyn Fn() -> Pin<Box<dyn Future<Output = Result<Features>> + Send>> + Send + Sync>;

#[derive(Default)]
pub struct LazyFeatures {
    loaded: OnceCell<Features>,
    load: Option<Load>,
}

impl LazyFeatures {
    pub fn new<F>(load: impl Fn() -> F + Send + Sync + 'static) -> Self
    where
        F: Future<Output = Result<Features>> + Send + 'static,
    {
        Self {
            loaded: OnceCell::new(),
            load: Some(Box::new(move || Box::pin(load()))),
        }
    }

    pub async fn get(&self) -> Result<Features> {
        let Some(load) = &self.load else {
            return Ok(Features::NONE);
        };
        self.loaded.get_or_try_init(load).await.copied()
    }
}

impl std::fmt::Debug for LazyFeatures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LazyFeatures")
            .field("loaded", &self.loaded.get())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn features_are_loaded_once_and_only_when_asked_for() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let lazy = LazyFeatures::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            async { Ok(Features::all()) }
        });

        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(lazy.get().await.unwrap(), Features::all());
        assert_eq!(lazy.get().await.unwrap(), Features::all());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn without_a_signed_in_user_there_are_no_features() {
        assert_eq!(LazyFeatures::default().get().await.unwrap(), Features::NONE);
    }
}
