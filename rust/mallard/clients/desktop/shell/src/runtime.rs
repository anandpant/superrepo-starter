use std::{future::Future, sync::LazyLock};

use tokio::runtime::{Builder, Handle, Runtime};

static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("mallard-io")
        .enable_all()
        .build()
        .expect("Mallard needs threads and an event queue for network I/O")
});

pub fn handle() -> &'static Handle {
    RUNTIME.handle()
}

pub async fn enter<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    std::future::poll_fn(|cx| {
        let _runtime = handle().enter();
        future.as_mut().poll(cx)
    })
    .await
}
