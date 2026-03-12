# crab-conductor-llm

The LLM integration layer for `crab-conductor`. It defines a provider-agnostic `ChatModel` trait, common message and tool types, and feature-gated provider stubs for OpenAI, Anthropic, and Ollama.

## Module Overview

```
src/
├── lib.rs            # Re-exports all public modules
├── message.rs        # Message, ToolCall, ToolResult, MessageChunk
├── model.rs          # ChatModel trait
├── tool.rs           # Tool trait + ToolRegistry
└── providers/
    ├── mod.rs        # Feature-gated re-exports
    ├── openai.rs     # OpenAiChatModel (feature = "openai")
    ├── anthropic.rs  # AnthropicChatModel (feature = "anthropic")
    └── ollama.rs     # OllamaChatModel (feature = "ollama")
```

---

## `message.rs` — Message Types

All communication with an LLM is expressed through these types.

### `Message`

A tagged-union representing one turn in a conversation. Serializes with `"role"` / `"content"` keys for easy JSON interop.

```rust
#[serde(tag = "role", content = "content")]
pub enum Message {
    System(String),                                     // role: "system"
    Human(String),                                      // role: "user"
    Ai(String),                                         // role: "assistant"
    Tool { tool_name: String, payload: serde_json::Value }, // role: "tool"
}
```

### `ToolCall`

Represents a model's request to invoke an external tool:

```rust
pub struct ToolCall {
    pub id: String,                  // unique call identifier
    pub name: String,                // tool name to dispatch
    pub arguments: serde_json::Value, // JSON arguments from the model
}
```

### `ToolResult`

The response returned after a tool is executed:

```rust
pub struct ToolResult {
    pub call_id: String,             // matches ToolCall::id
    pub output: serde_json::Value,   // tool's JSON output
}
```

### `MessageChunk`

Streamed partial output from the model:

```rust
pub struct MessageChunk {
    pub delta: String,   // incremental text token
}
```

---

## `model.rs` — `ChatModel` Trait

The central abstraction for any LLM backend:

```rust
#[async_trait]
pub trait ChatModel: Send + Sync {
    /// Single-shot completion — returns the full assistant message.
    async fn complete(&self, messages: Vec<Message>) -> anyhow::Result<Message>;

    /// Streaming completion — returns a stream of delta chunks.
    async fn complete_stream(
        &self,
        messages: Vec<Message>,
    ) -> anyhow::Result<BoxStream<'static, anyhow::Result<MessageChunk>>>;

    /// Execute tool calls returned by the model.
    /// Default implementation is a no-op that returns an empty vec.
    async fn invoke_tools(&self, calls: Vec<ToolCall>) -> anyhow::Result<Vec<ToolResult>> {
        let _ = calls;
        Ok(Vec::new())
    }
}
```

Implement this trait to plug in any LLM or mock. The `invoke_tools` default lets you opt in to tool use only when needed.

### Implementing a custom model

```rust
use crab_conductor_llm::model::ChatModel;
use crab_conductor_llm::message::{Message, MessageChunk};
use futures::stream::{self, BoxStream};

struct EchoModel;

#[async_trait::async_trait]
impl ChatModel for EchoModel {
    async fn complete(&self, messages: Vec<Message>) -> anyhow::Result<Message> {
        let last = messages.last().map(|m| format!("{m:?}")).unwrap_or_default();
        Ok(Message::Ai(format!("echo: {last}")))
    }

    async fn complete_stream(
        &self,
        _messages: Vec<Message>,
    ) -> anyhow::Result<BoxStream<'static, anyhow::Result<MessageChunk>>> {
        Ok(Box::pin(stream::empty()))
    }
}
```

---

## `tool.rs` — Tool Trait and Registry

### `Tool` trait

```rust
#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;
    async fn call(&self, args: serde_json::Value) -> anyhow::Result<ToolResult>;
}
```

Implement `Tool` for any side-effectful capability you want to expose to the model (web search, code execution, database lookup, etc.).

### `ToolRegistry`

A simple collection of `Box<dyn Tool>` that groups available tools together:

```rust
pub struct ToolRegistry {
    tools: Vec<Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self;
    pub fn register<T: Tool + 'static>(&mut self, tool: T);
    pub fn iter(&self) -> impl Iterator<Item = &Box<dyn Tool>>;
}
```

### Example

```rust
use crab_conductor_llm::tool::{Tool, ToolRegistry};
use crab_conductor_llm::message::ToolResult;

struct WebSearch;

#[async_trait::async_trait]
impl Tool for WebSearch {
    fn name(&self) -> &'static str { "web_search" }

    async fn call(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let query = args["query"].as_str().unwrap_or("");
        let results = do_search(query).await?;
        Ok(ToolResult { call_id: String::new(), output: serde_json::json!({ "results": results }) })
    }
}

let mut registry = ToolRegistry::new();
registry.register(WebSearch);
```

---

## `providers/` — LLM Provider Implementations

Providers are gated behind Cargo features so you only compile what you need.

### Feature flags

```toml
[dependencies]
crab-conductor-llm = { path = "...", features = ["openai"] }
# or: features = ["anthropic"]
# or: features = ["ollama"]
```

| Feature | Struct | Status |
|---|---|---|
| `openai` | `OpenAiChatModel` | Stub — not yet implemented |
| `anthropic` | `AnthropicChatModel` | Stub — not yet implemented |
| `ollama` | `OllamaChatModel` | Stub — not yet implemented |

### `openai.rs` (feature = `"openai"`)

```rust
pub struct OpenAiConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: Option<String>,  // override for Azure OpenAI / proxies
}

pub struct OpenAiChatModel {
    pub config: Arc<OpenAiConfig>,
}
```

`complete()` and `complete_stream()` return `bail!("not implemented yet")` and an empty stream, respectively. HTTP transport will be implemented via `reqwest`.

### `anthropic.rs` (feature = `"anthropic"`)

```rust
pub struct AnthropicChatModel;
```

Same stub status.

### `ollama.rs` (feature = `"ollama"`)

```rust
pub struct OllamaChatModel;
```

Same stub status. Intended for local model inference via the Ollama REST API.
