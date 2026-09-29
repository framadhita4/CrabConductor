use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;

use crate::error::OrchestratorGraphError;
use crate::orchestrator::Orchestrator;
use crate::worker::Worker;

use super::compiled::{BoxOrchestrator, BoxWorker, CompiledOrchestrator};

/// Fluent builder for constructing a validated orchestrator graph.
pub struct OrchestratorGraphBuilder<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    orchestrator: Option<BoxOrchestrator<S>>,
    workers: HashMap<String, BoxWorker<S>>,
}

impl<S> Default for OrchestratorGraphBuilder<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<S> OrchestratorGraphBuilder<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    pub fn new() -> Self {
        Self {
            orchestrator: None,
            workers: HashMap::new(),
        }
    }

    pub fn set_orchestrator<O>(mut self, orchestrator: O) -> Self
    where
        O: Orchestrator<S> + 'static,
    {
        self.orchestrator = Some(Arc::new(orchestrator));
        self
    }

    pub fn add_worker<W, I>(mut self, id: I, worker: W) -> Self
    where
        W: Worker<S> + 'static,
        I: Into<String>,
    {
        self.workers.insert(id.into(), Arc::new(worker));
        self
    }

    pub fn build(self) -> Result<CompiledOrchestrator<S>, OrchestratorGraphError> {
        let orchestrator = self
            .orchestrator
            .ok_or(OrchestratorGraphError::OrchestratorMissing)?;

        // In this centralized architecture the orchestrator is responsible for
        // only dispatching known worker ids at runtime, so there is no static
        // validation of worker references here.

        Ok(CompiledOrchestrator {
            orchestrator,
            workers: self.workers,
        })
    }
}
