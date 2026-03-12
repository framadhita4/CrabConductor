use serde::Serialize;

/// Simple merge trait for orchestrator state. Users can implement this for
/// their own state types to control how results from parallel workers are
/// combined.
pub trait Merge: Clone + Send + Sync + Serialize + 'static {
    fn merge(&self, other: &Self) -> Self;
}

impl<T> Merge for Option<T>
where
    T: Clone + Send + Sync + Serialize + 'static,
{
    fn merge(&self, other: &Self) -> Self {
        other.clone().or_else(|| self.clone())
    }
}

impl<T> Merge for Vec<T>
where
    T: Clone + Send + Sync + Serialize + 'static,
{
    fn merge(&self, other: &Self) -> Self {
        let mut out = self.clone();
        out.extend_from_slice(other);
        out
    }
}

pub mod channel;
