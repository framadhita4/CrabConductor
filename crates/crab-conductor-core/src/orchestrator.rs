use async_trait::async_trait;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub enum Decision {
    /// Dispatch a single worker by id.
    Dispatch(String),
    /// Dispatch multiple workers in parallel; their states will be merged.
    DispatchAll(Vec<String>),
    /// Interrupt the run and hand control back to the caller.
    Interrupt,
    /// Finish the run.
    Finish,
}

/// Central orchestrator trait. Implementations encapsulate all routing logic.
#[async_trait]
pub trait Orchestrator<S>: Send + Sync
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    async fn route(&self, state: &S) -> Decision;
}
