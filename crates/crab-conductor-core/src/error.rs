use thiserror::Error;

#[derive(Debug, Error)]
pub enum OrchestratorGraphError {
    #[error("orchestrator is not set")]
    OrchestratorMissing,

    #[error("worker with id '{0}' is missing")]
    WorkerMissing(String),
}

#[derive(Debug, Error)]
pub enum WorkerError {
    #[error("worker failed: {0}")]
    Failed(String),

    #[error("loop iteration {index} failed: {source}")]
    LoopIteration {
        index: usize,
        #[source]
        source: Box<WorkerError>,
    },
}

#[derive(Debug, Error)]
pub enum ExecutorError {
    #[error("graph error: {0}")]
    Graph(#[from] OrchestratorGraphError),

    #[error("worker error: {0}")]
    Worker(#[from] WorkerError),

    #[error("checkpoint error: {0}")]
    Checkpoint(#[from] CheckpointError),

    #[error("step limit {0} exceeded")]
    StepLimitExceeded(u64),
}

#[derive(Debug, Error)]
pub enum CheckpointError {
    #[error("checkpoint backend error: {0}")]
    Backend(String),
}
