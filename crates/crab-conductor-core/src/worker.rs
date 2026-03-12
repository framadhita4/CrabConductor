use async_trait::async_trait;
use serde::Serialize;

use crate::error::WorkerError;

/// Request passed to a worker. For now it only carries state,
/// but can later be extended with metadata like run_id, step, etc.
#[derive(Clone, Debug)]
pub struct WorkerRequest<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    pub state: S,
}

#[derive(Clone, Debug)]
pub struct WorkerOutput<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    pub state: S,
}

#[async_trait]
pub trait Worker<S>: Send + Sync
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    async fn execute(&self, request: WorkerRequest<S>) -> Result<WorkerOutput<S>, WorkerError>;
}
