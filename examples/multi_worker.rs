use crab_conductor::core::executor::Executor;
use crab_conductor::core::graph::OrchestratorGraphBuilder;
use crab_conductor::core::orchestrator::{Decision, Orchestrator};
use crab_conductor::core::state::Merge;
use crab_conductor::core::worker::{Worker, WorkerOutput, WorkerRequest};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
struct Numbers(Vec<u64>);

impl Merge for Numbers {
    fn merge(&self, other: &Self) -> Self {
        let mut all = self.0.clone();
        all.extend_from_slice(&other.0);
        Numbers(all)
    }
}

struct FanOutOrchestrator;

#[async_trait::async_trait]
impl Orchestrator<Numbers> for FanOutOrchestrator {
    async fn route(&self, state: &Numbers) -> Decision {
        if state.0.len() >= 4 {
            Decision::Finish
        } else {
            Decision::DispatchAll(vec!["a".into(), "b".into()])
        }
    }
}

struct PushA;
struct PushB;

#[async_trait::async_trait]
impl Worker<Numbers> for PushA {
    async fn execute(
        &self,
        request: WorkerRequest<Numbers>,
    ) -> Result<WorkerOutput<Numbers>, crab_conductor::core::error::WorkerError> {
        let mut v = request.state.0;
        v.push(1);
        Ok(WorkerOutput { state: Numbers(v) })
    }
}

#[async_trait::async_trait]
impl Worker<Numbers> for PushB {
    async fn execute(
        &self,
        request: WorkerRequest<Numbers>,
    ) -> Result<WorkerOutput<Numbers>, crab_conductor::core::error::WorkerError> {
        let mut v = request.state.0;
        v.push(2);
        Ok(WorkerOutput { state: Numbers(v) })
    }
}

#[tokio::main]
async fn main() {
    let graph = OrchestratorGraphBuilder::<Numbers>::new()
        .set_orchestrator(FanOutOrchestrator)
        .add_worker("a", PushA)
        .add_worker("b", PushB)
        .build()
        .expect("graph");

    let executor = Executor::new(graph);
    let run_id = uuid::Uuid::new_v4();
    let state = Numbers(Vec::new());

    let mut stream = executor.execute_stream(run_id, state, Option::<std::sync::Arc<crab_conductor::core::checkpoint::MemoryCheckpointer<Numbers>>>::None);

    use futures::StreamExt;
    while let Some(event) = stream.next().await {
        println!("event: {:?}", event);
    }
}
