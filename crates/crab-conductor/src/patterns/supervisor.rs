use std::sync::Arc;

use crab_conductor_core as core;
use crab_conductor_llm as llm;

use core::executor::Executor;
use core::graph::OrchestratorGraphBuilder;
use core::state::Merge;
use llm::model::ChatModel;

/// Simple supervisor agent that wires an LLM-backed orchestrator with a
/// user-provided state type and worker set. This is intentionally minimal;
/// users are expected to build richer abstractions on top.
pub struct SupervisorAgent<S>
where
    S: Merge,
{
    pub executor: Executor<S>,
    pub model: Arc<dyn ChatModel>,
}

impl<S> SupervisorAgent<S>
where
    S: Merge,
{
    pub fn new(executor: Executor<S>, model: Arc<dyn ChatModel>) -> Self {
        Self { executor, model }
    }
}
