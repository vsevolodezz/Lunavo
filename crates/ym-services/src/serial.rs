use futures::future::BoxFuture;
use tokio::runtime::Handle;
use tokio::sync::mpsc;

/// Requests which read/modify the same collection run in UI submission order.
pub(crate) struct SerialQueue(mpsc::UnboundedSender<BoxFuture<'static, ()>>);

impl SerialQueue {
    pub(crate) fn new(rt: &Handle) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<BoxFuture<'static, ()>>();
        rt.spawn(async move { while let Some(job) = rx.recv().await { job.await; } });
        Self(tx)
    }
    pub(crate) fn run(&self, job: impl std::future::Future<Output = ()> + Send + 'static) {
        let _ = self.0.send(Box::pin(job));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::sync::oneshot;

    #[tokio::test]
    async fn slow_read_cannot_overtake_following_mutations() {
        let q = SerialQueue::new(&Handle::current());
        let events = Arc::new(Mutex::new(Vec::new()));
        let (resume, wait) = oneshot::channel::<()>();
        let (done, finished) = oneshot::channel();
        let log = events.clone();
        q.run(async move {
            wait.await.unwrap();
            log.lock().unwrap().push("read");
        });
        let log = events.clone();
        q.run(async move { log.lock().unwrap().push("set"); });
        let log = events.clone();
        q.run(async move {
            log.lock().unwrap().push("clear");
            done.send(()).unwrap();
        });
        tokio::task::yield_now().await;
        assert!(events.lock().unwrap().is_empty());
        resume.send(()).unwrap();
        finished.await.unwrap();
        assert_eq!(*events.lock().unwrap(), vec!["read", "set", "clear"]);
    }
}
