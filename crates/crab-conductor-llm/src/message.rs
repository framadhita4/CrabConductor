use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "role", content = "content")]
pub enum Message {
    #[serde(rename = "system")]
    System(String),
    #[serde(rename = "user")]
    Human(String),
    #[serde(rename = "assistant")]
    Ai(String),
    #[serde(rename = "tool")]
    Tool { tool_name: String, payload: serde_json::Value },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub output: serde_json::Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MessageChunk {
    pub delta: String,
}
