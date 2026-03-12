//! Minimal stub example showing how a SupervisorAgent could be constructed.

use std::sync::Arc;

use crab_conductor::core::executor::Executor;
use crab_conductor::core::graph::OrchestratorGraphBuilder;
use crab_conductor::core::orchestrator::{Decision, Orchestrator};
use crab_conductor::core::state::Merge;
use crab_conductor::core::worker::{Worker, WorkerRequest, WorkerOutput};
use crab_conductor::patterns::supervisor::SupervisorAgent;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
struct DummyState;

impl Merge for DummyState {
    fn merge(&self, _other: &Self) -> Self {
        DummyState
    }
}

struct NoopOrchestrator;

#[async_trait::async_trait]
impl Orchestrator<DummyState> for NoopOrchestrator {
    async fn route(&self, _state: &DummyState) -> Decision {
        Decision::Finish
    }
}

struct NoopWorker;

#[async_trait::async_trait]
impl Worker<DummyState> for NoopWorker {
    async fn execute(
        &self,
        request: WorkerRequest<DummyState>,
    ) -> Result<WorkerOutput<DummyState>, crab_conductor::core::error::WorkerError> {
        Ok(WorkerOutput { state: request.state })
    }
}

struct DummyModel;

#[async_trait::async_trait]
impl crab_conductor::llm::model::ChatModel for DummyModel {
    async fn complete(&self, _messages: Vec<crab_conductor::llm::message::Message>) -> anyhow::Result<crab_conductor::llm::message::Message> {
        Ok(crab_conductor::llm::message::Message::Ai("ok".into()))
    }

    async fn complete_stream(
        &self,
        _messages: Vec<crab_conductor::llm::message::Message>,
    ) -> anyhow::Result<futures::stream::BoxStream<'static, anyhow::Result<crab_conductor::llm::message::MessageChunk>>> {
        Ok(Box::pin(futures::stream::empty()))
    }
}

#[tokio::main]
async fn main() {
    let graph = OrchestratorGraphBuilder::<DummyState>::new()
        .set_orchestrator(NoopOrchestrator)
        .add_worker("noop", NoopWorker)
        .build()
        .expect("graph");

    let executor = Executor::new(graph);
    let supervisor = SupervisorAgent::new(executor, Arc::new(DummyModel));

    let _ = supervisor;
}
