use std::sync::Arc;

use crab_conductor::core::executor::Executor;
use crab_conductor::core::graph::OrchestratorGraphBuilder;
use crab_conductor::core::orchestrator::{Decision, Orchestrator};
use crab_conductor::core::state::Merge;
use crab_conductor::core::worker::{Worker, WorkerRequest, WorkerOutput};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
struct CounterState {
    value: u64,
}

impl Merge for CounterState {
    fn merge(&self, other: &Self) -> Self {
        CounterState {
            value: self.value + other.value,
        }
    }
}

struct SimpleOrchestrator;

#[async_trait::async_trait]
impl Orchestrator<CounterState> for SimpleOrchestrator {
    async fn route(&self, state: &CounterState) -> Decision {
        if state.value >= 3 {
            Decision::Finish
        } else {
            Decision::Dispatch("inc".to_string())
        }
    }
}

struct IncrementWorker;

#[async_trait::async_trait]
impl Worker<CounterState> for IncrementWorker {
    async fn execute(
        &self,
        request: WorkerRequest<CounterState>,
    ) -> Result<WorkerOutput<CounterState>, crab_conductor::core::error::WorkerError> {
        Ok(WorkerOutput {
            state: CounterState {
                value: request.state.value + 1,
            },
        })
    }
}

#[tokio::main]
async fn main() {
    let graph = OrchestratorGraphBuilder::<CounterState>::new()
        .set_orchestrator(SimpleOrchestrator)
        .add_worker("inc", IncrementWorker)
        .build()
        .expect("graph should be valid");

    let executor = Executor::new(graph);
    let run_id = uuid::Uuid::new_v4();
    let state = CounterState { value: 0 };

    let mut stream = executor.execute_stream(run_id, state, Option::<Arc<crab_conductor::core::checkpoint::MemoryCheckpointer<CounterState>>>::None);

    use futures::StreamExt;
    while let Some(event) = stream.next().await {
        println!("event: {:?}", event);
    }
}
