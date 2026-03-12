use std::sync::Arc;

use futures::stream::BoxStream;
use futures::{StreamExt, future};
use serde::Serialize;
use uuid::Uuid;

use crate::checkpoint::Checkpointer;
use crate::error::ExecutorError;
use crate::graph::CompiledOrchestrator;
use crate::orchestrator::{Decision, Orchestrator};
use crate::state::Merge;
use crate::worker::{Worker, WorkerRequest};

/// Events emitted during execution.
#[derive(Clone, Debug)]
pub enum ExecutionEvent<S>
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    OrchestratorDecision { step: u64, decision: Decision },
    WorkerStarted { step: u64, worker_id: String },
    WorkerFinished { step: u64, worker_id: String },
    StateSnapshot { step: u64, state: S },
    Interrupted { step: u64, state: S },
    Finished { step: u64, state: S },
}

/// Centralized executor that owns a compiled orchestrator graph.
pub struct Executor<S>
where
    S: Merge,
{
    graph: Arc<CompiledOrchestrator<S>>,
    step_limit: u64,
}

impl<S> Executor<S>
where
    S: Merge,
{
    pub fn new(graph: CompiledOrchestrator<S>) -> Self {
        Self {
            graph: Arc::new(graph),
            step_limit: 1_000,
        }
    }

    pub fn with_step_limit(mut self, limit: u64) -> Self {
        self.step_limit = limit;
        self
    }

    /// Execute starting from an initial state, emitting a stream of events.
    pub fn execute_stream<C>(
        self,
        run_id: Uuid,
        initial_state: S,
        checkpointer: Option<Arc<C>>,
    ) -> BoxStream<'static, Result<ExecutionEvent<S>, ExecutorError>>
    where
        C: Checkpointer<S> + 'static,
    {
        let step_limit = self.step_limit;
        let graph = self.graph.clone();

        let stream = async_stream::try_stream! {
            let mut state = initial_state;
            let mut step: u64 = 0;

            loop {
                if step >= step_limit {
                    Err(ExecutorError::StepLimitExceeded(step_limit))?;
                }
                step += 1;

                let decision = graph.orchestrator.route(&state).await;
                yield ExecutionEvent::OrchestratorDecision { step, decision: decision.clone() };

                match decision {
                    Decision::Finish => {
                        if let Some(cp) = &checkpointer {
                            cp.save(run_id, step, &state).await?;
                        }
                        yield ExecutionEvent::Finished { step, state: state.clone() };
                        break;
                    }
                    Decision::Interrupt => {
                        if let Some(cp) = &checkpointer {
                            cp.save(run_id, step, &state).await?;
                        }
                        yield ExecutionEvent::Interrupted { step, state: state.clone() };
                        break;
                    }
                    Decision::Dispatch(worker_id) => {
                        let worker = graph
                            .get_worker(&worker_id)
                            .ok_or_else(|| ExecutorError::Graph(crate::error::OrchestratorGraphError::WorkerMissing(worker_id.clone())))?;

                        yield ExecutionEvent::WorkerStarted { step, worker_id: worker_id.clone() };
                        let output = worker
                            .execute(WorkerRequest { state: state.clone() })
                            .await?;
                        state = output.state;
                        yield ExecutionEvent::WorkerFinished { step, worker_id: worker_id.clone() };
                    }
                    Decision::DispatchAll(worker_ids) => {
                        let mut handles = Vec::new();
                        for worker_id in worker_ids.iter() {
                            let worker = graph
                                .get_worker(worker_id)
                                .ok_or_else(|| ExecutorError::Graph(crate::error::OrchestratorGraphError::WorkerMissing(worker_id.clone())))?;

                            let worker = worker.clone();
                            let worker_id_cloned = worker_id.clone();
                            let state_cloned = state.clone();

                            yield ExecutionEvent::WorkerStarted { step, worker_id: worker_id_cloned.clone() };

                            handles.push(tokio::spawn(async move {
                                let out = worker
                                    .execute(WorkerRequest { state: state_cloned })
                                    .await;
                                (worker_id_cloned, out)
                            }));
                        }

                        let results = future::join_all(handles).await;
                        for res in results {
                            let (wid, out) = res.expect("worker task panicked");
                            let out = out?;
                            state = state.merge(&out.state);
                            yield ExecutionEvent::WorkerFinished { step, worker_id: wid };
                        }
                    }
                }

                if let Some(cp) = &checkpointer {
                    cp.save(run_id, step, &state).await?;
                }

                yield ExecutionEvent::StateSnapshot { step, state: state.clone() };
            }
        };

        Box::pin(stream)
    }
}
