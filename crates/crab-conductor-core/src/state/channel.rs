use serde::Serialize;

/// LastValue channel: overwrite with the most recent value.
#[derive(Clone, Debug, Serialize)]
pub struct LastValue<T>(pub T)
where
    T: Clone + Send + Sync + Serialize + 'static;

/// Append channel for vectors.
#[derive(Clone, Debug, Serialize)]
pub struct AppendVec<T>(pub Vec<T>)
where
    T: Clone + Send + Sync + Serialize + 'static;

/// Generic reducer trait that can be used to plug custom merge
/// strategies into user-defined state types.
pub trait Reducer<T>: Send + Sync
where
    T: Clone + Send + Sync + Serialize + 'static,
{
    fn reduce(&self, left: &T, right: &T) -> T;
}
