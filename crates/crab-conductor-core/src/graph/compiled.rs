use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;

use crate::orchestrator::Orchestrator;
use crate::worker::Worker;

pub type BoxOrchestrator<S> = Arc<dyn Orchestrator<S>>;
pub type BoxWorker<S> = Arc<dyn Worker<S>>;

/// Fully validated orchestrator + worker registry.
pub struct CompiledOrchestrator<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    pub orchestrator: BoxOrchestrator<S>,
    pub workers: HashMap<String, BoxWorker<S>>,
}

impl<S> CompiledOrchestrator<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    pub fn get_worker(&self, id: &str) -> Option<&BoxWorker<S>> {
        self.workers.get(id)
    }
}
