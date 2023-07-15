use std::{
    collections::HashMap,
    fmt::{Debug, Display},
    future::Future,
    hash::Hash,
    sync::Arc,
};

use thiserror::Error;
use tokio::sync::{mpsc, RwLock};

#[derive(Debug, Error)]
pub enum NamedTaskPoolError<NameT: Display> {
    #[error("a task with the same name (`{0}`) has already been spawned")]
    TaskAlreadyExists(NameT),
    #[error("cannot send event to `{0}`, a task that does not exist")]
    TaskDoesNotExist(NameT),
}

/// note: dropping this will not abort the tasks
pub struct NamedTaskPool<
    NameT: Eq + Hash + Clone + Display + Send + Sync + 'static,
    EventT: Send + Debug + 'static,
> {
    pub task_handles: Arc<RwLock<HashMap<NameT, mpsc::Sender<EventT>>>>,
}

impl<
        NameT: Eq + Hash + Clone + Display + Send + Sync + 'static,
        EventT: Send + Debug + 'static,
    > NamedTaskPool<NameT, EventT>
{
    pub fn new() -> Self {
        NamedTaskPool {
            task_handles: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn spawn_as<T>(
        &mut self,
        name: NameT,
        task: impl FnOnce(mpsc::Receiver<EventT>) -> T,
    ) -> Result<(), NamedTaskPoolError<NameT>>
    where
        T: Future + Send + 'static,
        T::Output: Send + 'static,
    {
        let mut task_handles = self.task_handles.write().await;
        if task_handles.contains_key(&name) {
            return Err(NamedTaskPoolError::TaskAlreadyExists(name));
        }

        let (tx, rx) = mpsc::channel(100);

        let future = task(rx);

        let display_name = name.clone();
        task_handles.insert(name, tx);
        drop(task_handles);

        let task_handles = self.task_handles.clone();
        tokio::spawn(async move {
            if let Err(err) = tokio::spawn(future).await {
                eprintln!("Task {display_name} panicked: {err}");
                sentry::capture_error(&err);
            }

            let mut task_handles = task_handles.write().await;
            task_handles.remove(&display_name);
        });
        Ok(())
    }

    pub async fn send(
        &mut self,
        name: &NameT,
        event: EventT,
    ) -> Result<(), NamedTaskPoolError<NameT>> {
        let task_handles = self.task_handles.read().await;
        let Some(task) = task_handles.get(name) else {
            return Err(NamedTaskPoolError::TaskDoesNotExist(name.clone()));
        };

        task.send(event).await.unwrap();

        Ok(())
    }
}

impl<
        NameT: Eq + Hash + Clone + Display + Send + Sync + 'static,
        EventT: Send + Debug + Clone + 'static,
    > NamedTaskPool<NameT, EventT>
{
    pub async fn broadcast(&mut self, event: &EventT) {
        let task_handles = self.task_handles.read().await;

        for task in task_handles.values() {
            task.send(event.clone()).await.unwrap();
        }
    }
}

impl<
        NameT: Eq + Hash + Clone + Display + Send + Sync + 'static,
        EventT: Send + Debug + 'static,
    > Default for NamedTaskPool<NameT, EventT>
{
    fn default() -> Self {
        Self::new()
    }
}
