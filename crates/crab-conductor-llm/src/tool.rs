use async_trait::async_trait;
use serde_json::Value;

use crate::message::ToolResult;

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;

    async fn call(&self, args: Value) -> anyhow::Result<ToolResult>;
}

pub struct ToolRegistry {
    tools: Vec<Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self { tools: Vec::new() }
    }

    pub fn register<T: Tool + 'static>(&mut self, tool: T) {
        self.tools.push(Box::new(tool));
    }

    pub fn iter(&self) -> impl Iterator<Item = &Box<dyn Tool>> {
        self.tools.iter()
    }
}
