use std::num::NonZeroUsize;
use std::sync::Arc;

use async_trait::async_trait;
use futures::future::join_all;
use serde::Serialize;

use crate::error::WorkerError;
use crate::worker::{Worker, WorkerOutput, WorkerRequest};

/// Determines whether loop iterations run one after another or concurrently.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LoopMode {
    #[default]
    Sequential,
    Parallel,
}

/// Safety and scheduling options for a [`LoopWorker`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoopOptions {
    pub max_iterations: NonZeroUsize,
    pub mode: LoopMode,
}

impl LoopOptions {
    pub const fn new(max_iterations: NonZeroUsize, mode: LoopMode) -> Self {
        Self {
            max_iterations,
            mode,
        }
    }
}

impl Default for LoopOptions {
    fn default() -> Self {
        Self {
            max_iterations: NonZeroUsize::new(100).expect("100 is nonzero"),
            mode: LoopMode::Sequential,
        }
    }
}

/// Adapts application state to the generic loop runtime.
///
/// A controller selects the items, injects the current item into an iteration
/// state, and folds each iteration's output back into the accumulated state.
/// This keeps item-variable and result-aggregation policy outside the core.
pub trait LoopController<S>: Send + Sync
where
    S: Clone + Send + Sync + Serialize + 'static,
{
    type Item: Clone + Send + Sync + 'static;

    fn items(&self, state: &S) -> Result<Vec<Self::Item>, WorkerError>;

    fn prepare_iteration(&self, state: &S, index: usize, item: Self::Item) -> S;

    fn merge_iteration(&self, state: S, index: usize, output: S) -> S;

    /// Called after a sequential iteration has been merged.
    ///
    /// Parallel iterations are all scheduled at once, so early termination is
    /// intentionally unavailable in parallel mode.
    fn should_terminate(&self, _state: &S, _index: usize) -> bool {
        false
    }
}

/// A worker that executes another worker once for every selected item.
///
/// The wrapped worker can also be an application adapter around a compiled
/// subgraph, allowing a loop node to own an arbitrarily complex body without
/// teaching the core about application-specific graph or value types.
pub struct LoopWorker<S, I>
where
    S: Clone + Send + Sync + Serialize + 'static,
    I: Clone + Send + Sync + 'static,
{
    body: Arc<dyn Worker<S>>,
    controller: Arc<dyn LoopController<S, Item = I>>,
    options: LoopOptions,
}

impl<S, I> LoopWorker<S, I>
where
    S: Clone + Send + Sync + Serialize + 'static,
    I: Clone + Send + Sync + 'static,
{
    pub fn new<W, C>(body: W, controller: C, options: LoopOptions) -> Self
    where
        W: Worker<S> + 'static,
        C: LoopController<S, Item = I> + 'static,
    {
        Self::from_shared(Arc::new(body), Arc::new(controller), options)
    }

    pub fn from_shared(
        body: Arc<dyn Worker<S>>,
        controller: Arc<dyn LoopController<S, Item = I>>,
        options: LoopOptions,
    ) -> Self {
        Self {
            body,
            controller,
            options,
        }
    }

    async fn execute_sequential(&self, mut state: S, items: Vec<I>) -> Result<S, WorkerError> {
        for (index, item) in items
            .into_iter()
            .take(self.options.max_iterations.get())
            .enumerate()
        {
            let iteration_state = self.controller.prepare_iteration(&state, index, item);
            let output = self
                .body
                .execute(WorkerRequest {
                    state: iteration_state,
                })
                .await
                .map_err(|source| WorkerError::LoopIteration {
                    index,
                    source: Box::new(source),
                })?;
            state = self.controller.merge_iteration(state, index, output.state);
            if self.controller.should_terminate(&state, index) {
                break;
            }
        }
        Ok(state)
    }

    async fn execute_parallel(&self, state: S, items: Vec<I>) -> Result<S, WorkerError> {
        let initial_state = state.clone();
        let futures = items
            .into_iter()
            .take(self.options.max_iterations.get())
            .enumerate()
            .map(|(index, item)| {
                let body = self.body.clone();
                let iteration_state =
                    self.controller
                        .prepare_iteration(&initial_state, index, item);
                async move {
                    let result = body
                        .execute(WorkerRequest {
                            state: iteration_state,
                        })
                        .await;
                    (index, result)
                }
            });

        // join_all preserves input order, making state folding deterministic
        // even when iteration futures complete in a different order.
        let mut accumulated = state;
        for (index, result) in join_all(futures).await {
            let output = result.map_err(|source| WorkerError::LoopIteration {
                index,
                source: Box::new(source),
            })?;
            accumulated = self
                .controller
                .merge_iteration(accumulated, index, output.state);
        }
        Ok(accumulated)
    }
}

#[async_trait]
impl<S, I> Worker<S> for LoopWorker<S, I>
where
    S: Clone + Send + Sync + Serialize + 'static,
    I: Clone + Send + Sync + 'static,
{
    async fn execute(&self, request: WorkerRequest<S>) -> Result<WorkerOutput<S>, WorkerError> {
        let items = self.controller.items(&request.state)?;
        let state = match self.options.mode {
            LoopMode::Sequential => self.execute_sequential(request.state, items).await?,
            LoopMode::Parallel => self.execute_parallel(request.state, items).await?,
        };
        Ok(WorkerOutput { state })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[derive(Clone, Debug, Default, Serialize)]
    struct TestState {
        items: Vec<u64>,
        current: Option<u64>,
        results: Vec<u64>,
        stop_after: Option<usize>,
    }

    struct TestController;

    impl LoopController<TestState> for TestController {
        type Item = u64;

        fn items(&self, state: &TestState) -> Result<Vec<Self::Item>, WorkerError> {
            Ok(state.items.clone())
        }

        fn prepare_iteration(
            &self,
            state: &TestState,
            _index: usize,
            item: Self::Item,
        ) -> TestState {
            let mut iteration = state.clone();
            iteration.current = Some(item);
            iteration.results.clear();
            iteration
        }

        fn merge_iteration(
            &self,
            mut state: TestState,
            _index: usize,
            output: TestState,
        ) -> TestState {
            state.results.extend(output.results);
            state
        }

        fn should_terminate(&self, state: &TestState, _index: usize) -> bool {
            state
                .stop_after
                .is_some_and(|limit| state.results.len() >= limit)
        }
    }

    struct DoubleWorker;

    #[async_trait]
    impl Worker<TestState> for DoubleWorker {
        async fn execute(
            &self,
            mut request: WorkerRequest<TestState>,
        ) -> Result<WorkerOutput<TestState>, WorkerError> {
            let item = request.state.current.expect("controller sets current item");
            // Force parallel iterations to finish out of order.
            tokio::time::sleep(Duration::from_millis(4 - item.min(3))).await;
            request.state.results.push(item * 2);
            Ok(WorkerOutput {
                state: request.state,
            })
        }
    }

    struct FailingWorker;

    #[async_trait]
    impl Worker<TestState> for FailingWorker {
        async fn execute(
            &self,
            request: WorkerRequest<TestState>,
        ) -> Result<WorkerOutput<TestState>, WorkerError> {
            if request.state.current == Some(2) {
                return Err(WorkerError::Failed("boom".into()));
            }
            Ok(WorkerOutput {
                state: request.state,
            })
        }
    }

    fn state() -> TestState {
        TestState {
            items: vec![1, 2, 3],
            ..TestState::default()
        }
    }

    #[tokio::test]
    async fn sequential_loop_merges_outputs_and_honors_termination() {
        let loop_worker = LoopWorker::new(DoubleWorker, TestController, LoopOptions::default());
        let mut initial = state();
        initial.stop_after = Some(2);

        let output = loop_worker
            .execute(WorkerRequest { state: initial })
            .await
            .unwrap();

        assert_eq!(output.state.results, vec![2, 4]);
    }

    #[tokio::test]
    async fn parallel_loop_folds_results_in_item_order() {
        let loop_worker = LoopWorker::new(
            DoubleWorker,
            TestController,
            LoopOptions::new(NonZeroUsize::new(10).unwrap(), LoopMode::Parallel),
        );

        let output = loop_worker
            .execute(WorkerRequest { state: state() })
            .await
            .unwrap();

        assert_eq!(output.state.results, vec![2, 4, 6]);
    }

    #[tokio::test]
    async fn max_iterations_caps_work() {
        let loop_worker = LoopWorker::new(
            DoubleWorker,
            TestController,
            LoopOptions::new(NonZeroUsize::new(2).unwrap(), LoopMode::Sequential),
        );

        let output = loop_worker
            .execute(WorkerRequest { state: state() })
            .await
            .unwrap();

        assert_eq!(output.state.results, vec![2, 4]);
    }

    #[tokio::test]
    async fn reports_the_failing_iteration() {
        let loop_worker = LoopWorker::new(FailingWorker, TestController, LoopOptions::default());

        let error = loop_worker
            .execute(WorkerRequest { state: state() })
            .await
            .unwrap_err();

        assert!(matches!(error, WorkerError::LoopIteration { index: 1, .. }));
        assert_eq!(
            error.to_string(),
            "loop iteration 1 failed: worker failed: boom"
        );
    }
}
