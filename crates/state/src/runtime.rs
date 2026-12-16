use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::Runtime;
use tokio::sync::oneshot;

pub fn tokio_runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("lectureright-io")
            .build()
            .expect("failed to initialize Tokio runtime")
    })
}

/// Spawn a Tokio future on the background multi-thread runtime and return an awaitable
/// receiver compatible with GPUI's executor.
pub fn spawn_tokio<F, T>(fut: F) -> oneshot::Receiver<T>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = oneshot::channel();
    tokio_runtime().spawn(async move {
        let out = fut.await;
        let _ = tx.send(out);
    });
    rx
}
