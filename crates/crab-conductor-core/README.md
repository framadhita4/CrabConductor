# crab-conductor-core

The runtime engine of the `crab-conductor` workspace. It provides the foundational traits and the execution loop that powers every agentic workflow.

## Module Overview

```
src/
├── lib.rs            # Re-exports all public modules
├── error.rs          # Typed error enums
├── orchestrator.rs   # Orchestrator trait + Decision enum
├── worker.rs         # Worker trait + request/output types
├── loop_worker.rs    # Reusable sequential/parallel loop worker
├── executor.rs       # Executor: streaming execution loop
├── graph/
│   ├── mod.rs        # Re-exports builder and compiled types
│   ├── builder.rs    # OrchestratorGraphBuilder
│   └── compiled.rs   # CompiledOrchestrator, BoxOrchestrator, BoxWorker
├── state/
│   ├── mod.rs        # Merge trait + built-in impls
│   └── channel.rs    # LastValue<T> and AppendVec<T> channel types
└── checkpoint/
    └── mod.rs        # Checkpointer trait + MemoryCheckpointer
```

---

## `error.rs` — Error Types

Three typed error enums cover the main failure modes:

```rust
pub enum OrchestratorGraphError {
    OrchestratorMissing,          // build() called without set_orchestrator()
    WorkerMissing(String),        // Decision dispatched an unknown worker id
}

pub enum WorkerError {
    Failed(String),               // worker returned an application-level error
}

pub enum ExecutorError {
    Graph(OrchestratorGraphError),
    Worker(WorkerError),
    Checkpoint(CheckpointError),
    StepLimitExceeded(u64),       // safety valve: configurable step cap
}

pub enum CheckpointError {
    Backend(String),              // arbitrary backend failure message
}
```

All enums derive `thiserror::Error` and `Debug`.

---

## `orchestrator.rs` — Routing Logic

```rust
pub enum Decision {
    Dispatch(String),           // run one worker by id
    DispatchAll(Vec<String>),   // run many workers in parallel, then merge
    Interrupt,                  // pause and return control to the caller
    Finish,                     // end the run
}

#[async_trait]
pub trait Orchestrator<S>: Send + Sync
where S: Clone + Send + Sync + Serialize + 'static,
{
    async fn route(&self, state: &S) -> Decision;
}
```

Implement `Orchestrator<S>` to encode all routing logic for your workflow. The orchestrator is the "brain" — it never mutates state directly; it only decides which worker(s) to call next.

### Example

```rust
struct MyOrchestrator;

#[async_trait::async_trait]
impl Orchestrator<MyState> for MyOrchestrator {
    async fn route(&self, state: &MyState) -> Decision {
        match state.phase {
            Phase::Planning  => Decision::Dispatch("planner".into()),
            Phase::Executing => Decision::DispatchAll(vec!["step_a".into(), "step_b".into()]),
            Phase::Done      => Decision::Finish,
        }
    }
}
```

---

## `worker.rs` — Units of Work

```rust
pub struct WorkerRequest<S> {
    pub state: S,
}

pub struct WorkerOutput<S> {
    pub state: S,
}

#[async_trait]
pub trait Worker<S>: Send + Sync
where S: Clone + Send + Sync + Serialize + 'static,
{
    async fn execute(&self, request: WorkerRequest<S>)
        -> Result<WorkerOutput<S>, WorkerError>;
}
```

Workers are pure state transformers — they receive the current state and return a new one. Workers must be `Send + Sync` so they can run concurrently in parallel fan-out.

### Example

```rust
struct SummarizeWorker;

#[async_trait::async_trait]
impl Worker<AgentState> for SummarizeWorker {
    async fn execute(&self, req: WorkerRequest<AgentState>)
        -> Result<WorkerOutput<AgentState>, WorkerError>
    {
        let summary = do_summarize(&req.state.text).await
            .map_err(|e| WorkerError::Failed(e.to_string()))?;
        Ok(WorkerOutput { state: AgentState { summary, ..req.state } })
    }
}
```

### Loop workers

`LoopWorker` adapts any worker (including an adapter around a compiled
subgraph) into a bounded for-each operation. Application code implements
`LoopController` to select items, inject an item into per-iteration state,
merge each result, and optionally terminate a sequential loop early.

```rust
use std::num::NonZeroUsize;
use crab_conductor_core::loop_worker::{LoopMode, LoopOptions, LoopWorker};

let loop_worker = LoopWorker::new(
    body_worker,
    controller,
    LoopOptions::new(NonZeroUsize::new(100).unwrap(), LoopMode::Sequential),
);
```

Sequential mode passes the accumulated state into the next iteration and can
stop through `LoopController::should_terminate`. Parallel mode prepares every
iteration from the same initial state and folds completed outputs in item order,
so aggregation stays deterministic even when work finishes out of order.
`max_iterations` caps the selected items in both modes.

---

## `graph/` — Building the Execution Graph

### `builder.rs` — `OrchestratorGraphBuilder`

The builder follows a fluent API:

```rust
let graph = OrchestratorGraphBuilder::<MyState>::new()
    .set_orchestrator(MyOrchestrator)          // required
    .add_worker("step_a", WorkerA)             // id can be any Into<String>
    .add_worker("step_b", WorkerB)
    .build()?;                                 // returns Err(OrchestratorGraphError) if orchestrator is missing
```

`build()` validates that an orchestrator was provided and returns a `CompiledOrchestrator<S>`.

### `compiled.rs` — `CompiledOrchestrator`

```rust
pub type BoxOrchestrator<S> = Arc<dyn Orchestrator<S>>;
pub type BoxWorker<S>       = Arc<dyn Worker<S>>;

pub struct CompiledOrchestrator<S> {
    pub orchestrator: BoxOrchestrator<S>,
    pub workers: HashMap<String, BoxWorker<S>>,
}
```

`CompiledOrchestrator` owns the orchestrator and worker registry. It exposes `get_worker(id)` for the executor to look up workers by the ids returned in `Decision::Dispatch` / `Decision::DispatchAll`.

---

## `state/` — State Merging

### `Merge` trait

The `Merge` trait is required on every state type used with the executor. It defines how two partial states produced by parallel workers are combined.

```rust
pub trait Merge: Clone + Send + Sync + Serialize + 'static {
    fn merge(&self, other: &Self) -> Self;
}
```

Built-in implementations:

| Type | Merge behaviour |
|---|---|
| `Option<T>` | `other` wins if `Some`, otherwise falls back to `self` |
| `Vec<T>` | concatenates `self` then `other` |

For struct states you implement `Merge` manually and decide field-by-field semantics.

### `channel.rs` — Channel Primitives

Two wrapper types express common reduce patterns:

```rust
pub struct LastValue<T>(pub T);   // last writer wins
pub struct AppendVec<T>(pub Vec<T>); // accumulates all values
```

A `Reducer<T>` trait lets you attach custom reduce logic to a channel type:

```rust
pub trait Reducer<T>: Send + Sync {
    fn reduce(&self, left: &T, right: &T) -> T;
}
```

---

## `executor.rs` — Streaming Execution Loop

### `ExecutionEvent`

Every meaningful transition emits one of these variants:

```rust
pub enum ExecutionEvent<S> {
    OrchestratorDecision { step: u64, decision: Decision },
    WorkerStarted  { step: u64, worker_id: String },
    WorkerFinished { step: u64, worker_id: String },
    StateSnapshot  { step: u64, state: S },
    Interrupted    { step: u64, state: S },
    Finished       { step: u64, state: S },
}
```

### `Executor`

```rust
pub struct Executor<S: Merge> {
    graph: Arc<CompiledOrchestrator<S>>,
    step_limit: u64,   // default: 1_000
}

impl<S: Merge> Executor<S> {
    pub fn new(graph: CompiledOrchestrator<S>) -> Self;
    pub fn with_step_limit(self, limit: u64) -> Self;

    pub fn execute_stream<C>(
        self,
        run_id: Uuid,
        initial_state: S,
        checkpointer: Option<Arc<C>>,
    ) -> BoxStream<'static, Result<ExecutionEvent<S>, ExecutorError>>
    where C: Checkpointer<S> + 'static;
}
```

The execution loop:

1. Call `orchestrator.route(&state)` → emit `OrchestratorDecision`.
2. On `Dispatch(id)`: look up the worker, emit `WorkerStarted`, run it, emit `WorkerFinished`, replace state with worker output.
3. On `DispatchAll(ids)`: run all workers concurrently with `futures::future::join_all`, emit started/finished events for each, merge all outputs into state.
4. On `Interrupt`: emit `Interrupted` and stop.
5. On `Finish`: emit `Finished` and stop.
6. If `step_limit` is exceeded: emit `Err(ExecutorError::StepLimitExceeded)`.
7. If a checkpointer is provided, `save(run_id, step, &state)` is called after each step.

### Usage

```rust
use std::sync::Arc;
use futures::StreamExt;

let mut stream = Executor::new(graph)
    .with_step_limit(500)
    .execute_stream(
        uuid::Uuid::new_v4(),
        initial_state,
        Some(Arc::new(MemoryCheckpointer::new())),
    );

while let Some(event) = stream.next().await {
    match event? {
        ExecutionEvent::StateSnapshot { step, state } => println!("step {step}: {state:?}"),
        ExecutionEvent::Finished { state, .. } => println!("done: {state:?}"),
        _ => {}
    }
}
```

---

## `checkpoint/` — State Persistence

### `Checkpointer` trait

```rust
#[async_trait]
pub trait Checkpointer<S>: Send + Sync {
    async fn save(&self, run_id: Uuid, step: u64, state: &S) -> Result<(), CheckpointError>;
    async fn load_latest(&self, run_id: Uuid) -> Result<Option<S>, CheckpointError>;
    async fn list_steps(&self, run_id: Uuid) -> Result<Vec<u64>, CheckpointError>;
}
```

Implement this trait to back checkpoints with any storage (database, file, etc.).

### `MemoryCheckpointer`

An in-memory reference implementation backed by `BTreeMap<(Uuid, u64), S>` behind an `Arc<RwLock<_>>`. Suitable for testing and short-lived runs.

```rust
let checkpointer = Arc::new(MemoryCheckpointer::<MyState>::new());
```

Checkpoints are keyed by `(run_id, step)`. `load_latest` returns the entry with the highest step number for a given `run_id`.
