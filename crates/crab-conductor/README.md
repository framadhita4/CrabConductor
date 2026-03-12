# crab-conductor

The façade crate for the `crab-conductor` workspace. It re-exports both `crab-conductor-core` and `crab-conductor-llm` under a single entry point and adds higher-level agentic patterns on top.

## Module Overview

```
src/
├── lib.rs              # Re-exports core and llm; exposes patterns module
├── prelude.rs          # Glob re-exports of core::* and llm::*
└── patterns/
    ├── mod.rs          # pub mod plan_execute; pub mod supervisor;
    ├── supervisor.rs   # SupervisorAgent<S>
    └── plan_execute.rs # PlanAndExecute (placeholder)
```

---

## `lib.rs` — Re-exports

```rust
pub use crab_conductor_core as core;
pub use crab_conductor_llm  as llm;

pub mod patterns;
pub mod prelude;
```

Access the full core and LLM APIs through this crate:

```rust
use crab_conductor::core::executor::Executor;
use crab_conductor::core::graph::OrchestratorGraphBuilder;
use crab_conductor::llm::model::ChatModel;
```

---

## `prelude.rs` — One-line Import

```rust
pub use crate::core::*;
pub use crate::llm::*;
```

Use `crab_conductor::prelude::*` to bring every public symbol from both sub-crates into scope at once. Useful for quick prototypes.

```rust
use crab_conductor::prelude::*;
```

---

## `patterns/supervisor.rs` — `SupervisorAgent`

A `SupervisorAgent` combines an `Executor` with a `ChatModel` to build a "supervisor" style agent: the model acts as the orchestrator's brain, deciding which workers to dispatch based on the conversation context.

```rust
pub struct SupervisorAgent<S: Merge> {
    pub executor: Executor<S>,
    pub model: Arc<dyn ChatModel>,
}

impl<S: Merge> SupervisorAgent<S> {
    pub fn new(executor: Executor<S>, model: Arc<dyn ChatModel>) -> Self;
}
```

### Construction

```rust
use std::sync::Arc;
use crab_conductor::patterns::supervisor::SupervisorAgent;

let graph = OrchestratorGraphBuilder::<MyState>::new()
    .set_orchestrator(my_orchestrator)
    .add_worker("tool_a", WorkerA)
    .build()?;

let agent = SupervisorAgent::new(
    Executor::new(graph),
    Arc::new(my_chat_model),
);
```

The `executor` field drives the workflow step loop. The `model` field is available to the supervisor's orchestrator implementation to query the LLM and produce `Decision` values.

> **Note:** The pattern is currently a structural scaffold. The loop connecting `model` completions back into orchestrator routing decisions is not yet wired up.

---

## `patterns/plan_execute.rs` — `PlanAndExecute`

```rust
pub struct PlanAndExecute;
```

Placeholder for the Plan-and-Execute pattern, where a planner LLM first produces a step-by-step plan and then an executor works through each step sequentially. Not yet implemented.

---

## Examples

The workspace `examples/` directory contains runnable programs that use this crate:

### `simple_orchestrator.rs`

Demonstrates the minimal orchestrator–worker loop. A `CounterState` is incremented by one per step until it reaches 3, then the run finishes.

```
step 0: OrchestratorDecision { decision: Dispatch("inc") }
step 0: WorkerStarted { worker_id: "inc" }
step 0: WorkerFinished { worker_id: "inc" }
step 0: StateSnapshot { state: CounterState { value: 1 } }
...
step 2: Finished { state: CounterState { value: 3 } }
```

Run:

```bash
cargo run --example simple_orchestrator
```

### `multi_worker.rs`

Demonstrates `DispatchAll` fan-out. Two workers (`PushA` appends `1`, `PushB` appends `2`) run in parallel each step. Their `Numbers(Vec<u64>)` outputs are merged by concatenation. The run finishes once the vector has at least 4 elements.

```
step 0: OrchestratorDecision { decision: DispatchAll(["a", "b"]) }
step 0: WorkerStarted { worker_id: "a" }
step 0: WorkerStarted { worker_id: "b" }
...
step 1: Finished { state: Numbers([1, 2, 1, 2]) }
```

Run:

```bash
cargo run --example multi_worker
```

### `supervisor_agent.rs`

A compile-time smoke test confirming that `SupervisorAgent` can be constructed with a custom `DummyModel` and dropped without errors. Useful as a template for wiring in a real `ChatModel`.

Run:

```bash
cargo run --example supervisor_agent
```
