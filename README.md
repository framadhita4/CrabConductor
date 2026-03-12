# crab-conductor

A Rust framework for building orchestrated, stateful agentic workflows — inspired by [LangGraph](https://github.com/langchain-ai/langgraph). It provides a typed, async execution engine that drives a graph of workers controlled by a central orchestrator, with built-in support for streaming events, parallel fan-out, state merging, and checkpointing.

## Workspace Structure

```
crab-conductor/
├── crates/
│   ├── crab-conductor-core/   # Runtime engine: orchestrator, workers, executor, state, checkpoint
│   ├── crab-conductor-llm/    # LLM abstraction: ChatModel trait, message types, provider stubs
│   └── crab-conductor/        # Façade crate: re-exports core + llm, higher-level patterns
└── examples/
    ├── simple_orchestrator.rs  # Single-worker loop with a counter state
    ├── multi_worker.rs         # Parallel fan-out with DispatchAll
    └── supervisor_agent.rs     # SupervisorAgent construction smoke test
```

## Crates

| Crate                                                           | Description                                                                        |
| --------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| [`crab-conductor-core`](./crates/crab-conductor-core/README.md) | Core runtime — traits, executor loop, state merging, checkpointing                 |
| [`crab-conductor-llm`](./crates/crab-conductor-llm/README.md)   | LLM integration layer — `ChatModel` trait, messages, tool registry, provider stubs |
| [`crab-conductor`](./crates/crab-conductor/README.md)           | Façade and high-level patterns — `SupervisorAgent`, `PlanAndExecute`               |

## Core Concepts

### State

All execution is driven by a shared, typed state `S`. Every worker receives the current state and returns a new state. When multiple workers run in parallel, their outputs are merged using the `Merge` trait.

### Orchestrator

An `Orchestrator<S>` inspects the current state and returns a `Decision`:

- `Dispatch(id)` — run one worker
- `DispatchAll(ids)` — run multiple workers in parallel, then merge their outputs
- `Interrupt` — pause execution and return control to the caller
- `Finish` — end the run

### Worker

A `Worker<S>` is the unit of work. It receives a `WorkerRequest<S>` and returns a `WorkerOutput<S>` or a `WorkerError`.

### Executor

The `Executor` drives the orchestrator–worker loop, emitting a stream of `ExecutionEvent<S>` values that let callers observe every step in real time.

### Checkpoint

A `Checkpointer<S>` can be supplied to persist state after each step, enabling resumable runs. An in-memory implementation (`MemoryCheckpointer`) is included.

## Quick Start

Add the façade crate to your `Cargo.toml`:

```toml
[dependencies]
crab-conductor = { path = "crates/crab-conductor" }
async-trait = "0.1"
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["full"] }
uuid = { version = "1", features = ["v4"] }
futures = "0.3"
```

### Minimal example

```rust
use crab_conductor::core::executor::Executor;
use crab_conductor::core::graph::OrchestratorGraphBuilder;
use crab_conductor::core::orchestrator::{Decision, Orchestrator};
use crab_conductor::core::state::Merge;
use crab_conductor::core::worker::{Worker, WorkerOutput, WorkerRequest};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
struct CounterState { value: u64 }

impl Merge for CounterState {
    fn merge(&self, other: &Self) -> Self {
        CounterState { value: self.value + other.value }
    }
}

struct SimpleOrchestrator;

#[async_trait::async_trait]
impl Orchestrator<CounterState> for SimpleOrchestrator {
    async fn route(&self, state: &CounterState) -> Decision {
        if state.value >= 3 { Decision::Finish } else { Decision::Dispatch("inc".into()) }
    }
}

struct IncrementWorker;

#[async_trait::async_trait]
impl Worker<CounterState> for IncrementWorker {
    async fn execute(&self, req: WorkerRequest<CounterState>)
        -> Result<WorkerOutput<CounterState>, crab_conductor::core::error::WorkerError>
    {
        Ok(WorkerOutput { state: CounterState { value: req.state.value + 1 } })
    }
}

#[tokio::main]
async fn main() {
    let graph = OrchestratorGraphBuilder::<CounterState>::new()
        .set_orchestrator(SimpleOrchestrator)
        .add_worker("inc", IncrementWorker)
        .build()
        .unwrap();

    let mut stream = Executor::new(graph)
        .execute_stream(uuid::Uuid::new_v4(), CounterState { value: 0 }, None::<std::sync::Arc<crab_conductor::core::checkpoint::MemoryCheckpointer<_>>>);

    use futures::StreamExt;
    while let Some(event) = stream.next().await {
        println!("{event:?}");
    }
}
```

Run the bundled examples with:

```bash
cargo run --example simple_orchestrator
cargo run --example multi_worker
cargo run --example supervisor_agent
```

## Status

This project is in early development. The LLM provider implementations (OpenAI, Anthropic, Ollama) are stubbed and not yet functional.
