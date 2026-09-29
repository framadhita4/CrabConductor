use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde::Serialize;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::error::CheckpointError;

#[async_trait]
pub trait Checkpointer<S>: Send + Sync
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    async fn save(&self, run_id: Uuid, step: u64, state: &S) -> Result<(), CheckpointError>;

    async fn load_latest(&self, run_id: Uuid) -> Result<Option<S>, CheckpointError>;

    async fn list_steps(&self, run_id: Uuid) -> Result<Vec<u64>, CheckpointError>;
}

/// Simple in-memory checkpointer useful for tests and local runs.
pub struct MemoryCheckpointer<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    inner: Arc<RwLock<BTreeMap<(Uuid, u64), S>>>,
}

impl<S> Default for MemoryCheckpointer<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<S> MemoryCheckpointer<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(BTreeMap::new())),
        }
    }
}

#[async_trait]
impl<S> Checkpointer<S> for MemoryCheckpointer<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    async fn save(&self, run_id: Uuid, step: u64, state: &S) -> Result<(), CheckpointError> {
        let mut guard = self.inner.write().await;
        guard.insert((run_id, step), state.clone());
        Ok(())
    }

    async fn load_latest(&self, run_id: Uuid) -> Result<Option<S>, CheckpointError> {
        let guard = self.inner.read().await;
        let latest = guard
            .iter()
            .rev()
            .find(|((id, _), _)| *id == run_id)
            .map(|(_, state)| state.clone());
        Ok(latest)
    }

    async fn list_steps(&self, run_id: Uuid) -> Result<Vec<u64>, CheckpointError> {
        let guard = self.inner.read().await;
        let steps: Vec<u64> = guard
            .keys()
            .filter(|(id, _)| *id == run_id)
            .map(|(_, step)| *step)
            .collect();
        Ok(steps)
    }
}
