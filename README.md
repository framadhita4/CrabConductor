# crab-conductor

A Rust framework for stateful agent workflows. Workers operate on typed state; an
orchestrator routes work through the executor, with streaming execution events,
parallel dispatch, merging, and checkpointing.

## Workspace

| Crate                      | Purpose                                                      |
| -------------------------- | ------------------------------------------------------------ |
| `crab-conductor-core`      | Orchestrator, workers, executor, graph, state, checkpointing |
| `crab-conductor-openai`    | OpenAI-compatible Chat Completions, Responses, embeddings    |
| `crab-conductor-anthropic` | Anthropic-compatible Messages and token counting             |
| `crab-conductor-http`      | Shared HTTP errors and incremental SSE decoding              |

The orchestration directory is an independent Cargo workspace. From this directory:

```sh
cargo test --workspace
cargo clippy -p crab-conductor-openai -p crab-conductor-anthropic -p crab-conductor-http --all-targets --no-deps -- -D warnings
```

See [core documentation](crates/crab-conductor-core/README.md) for runtime concepts.
The files in the top-level `examples/` directory are historical sketches, not
registered Cargo examples; some reference façade crates that are not present.

## Provider configuration

Add the provider crates using paths relative to your application's manifest:

```toml
[dependencies]
crab-conductor-openai = { path = "crates/crab-conductor-openai" }
crab-conductor-anthropic = { path = "crates/crab-conductor-anthropic" }
serde_json = "1"
futures = "0.3"
```

`ClientConfig::default()` reads `OPENAI_API_KEY` or `ANTHROPIC_API_KEY`.
`ClientConfig::new(key)` supplies the key explicitly. API roots default to
`https://api.openai.com/v1` and `https://api.anthropic.com/v1`; override them with
`OPENAI_BASE_URL`, `ANTHROPIC_BASE_URL`, or `with_base_url(...)`. Include the API
prefix (normally `/v1`), not the endpoint path. Trailing slashes are accepted.
Model IDs are supplied by the caller; no model is hardcoded.

OpenAI uses Bearer authentication and optionally `OPENAI_ORGANIZATION` (or the
config's `organization` field). Anthropic uses `x-api-key` and
`anthropic-version: 2023-06-01`; `with_version(...)` and `with_beta(...)` customize
version and beta headers. Config debug output redacts the API key.

Both clients accept a custom `reqwest::Client` through `with_http_client(config,
http_client)`. Use that for timeouts, proxy/TLS configuration, or default headers
such as `OpenAI-Project`. Requests are not retried automatically; applications
choose their retry/backoff policy, especially after partial streamed output.

## OpenAI

```rust,no_run
use crab_conductor_openai::{ClientConfig, OpenAIClient};
use crab_conductor_openai::chat::{ChatCompletionRequest, ChatMessage, Role};
use crab_conductor_openai::responses::ResponseRequest;

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let client = OpenAIClient::new(ClientConfig::default());
let model = std::env::var("OPENAI_MODEL")?;
let chat = client.chat_completion(ChatCompletionRequest::new(
    &model, vec![ChatMessage::new(Role::User, "Hello")],
)).await?;
let response = client.create_response(ResponseRequest::new(&model, "Hello")).await?;
println!("{}", response.output_text());
# Ok(()) }
```

`chat_completion_json` and `chat_completion_stream_json` accept native JSON,
including multimodal messages, tool schemas with `strict`, structured output,
`max_completion_tokens`, reasoning controls and provider extensions. The original
typed chat API remains available for text and function-tool conversations.

`ResponseRequest` accepts a string or native input-item array. Its `options` map
supports `instructions`, `tools`, `previous_response_id`, `reasoning`, `text`, and
other native fields. Output items and usage retain their complete JSON payloads.
Reuse reasoning items and function-call outputs according to the Responses API
contract when managing conversation history yourself.

`create_embedding` supports batches of strings and float vectors.
`create_embedding_json` additionally preserves native token-array input and
base64 output. `EmbeddingRequest::new(model, input)` initializes optional fields.

## Anthropic

```rust,no_run
use crab_conductor_anthropic::{AnthropicClient, ClientConfig};
use crab_conductor_anthropic::messages::{Message, MessageRequest, Role};
use serde_json::json;

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let client = AnthropicClient::new(ClientConfig::default());
let mut request = MessageRequest::new(
    std::env::var("ANTHROPIC_MODEL")?, vec![Message::new(Role::User, "Hello")], 1024,
);
request.system = Some(json!("Answer concisely."));
request.options.insert("tools".into(), json!([{
    "name": "lookup", "description": "Look up a record",
    "input_schema": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}
}]));
let response = client.create_message(request).await?;
println!("{}", response.output_text());
let assistant_turn = response.into_message();
# Ok(()) }
```

Message content accepts text or native content-block arrays, preserving images,
documents, tool use/results, thinking signatures, and cache controls. `system` is
a top-level field. `options` carries native settings such as `tool_choice`,
`thinking`, `output_config`, `stop_sequences`, and sampling controls. Do not put
reserved typed fields (`model`, `messages`, `max_tokens`, `system`) in `options`.
The same restriction applies to `ResponseRequest` (`model`, `input`).

For a tool round trip, append `response.into_message()`, execute the requested
tools in your application, then append a user message whose content contains
`{"type":"tool_result","tool_use_id":"...","content":"..."}` blocks.
Keeping the original assistant blocks preserves signed thinking and tool IDs.
The clients do not execute tools themselves.

`count_tokens(TokenCountRequest::new(model, messages))` calls
`/messages/count_tokens`. Its optional `system` and `options` fields support the
native token-count request without adding generation-only fields.
`create_message_json` and `count_tokens_json` provide native JSON access.

## Streaming and errors

```rust,no_run
use crab_conductor_anthropic::{AnthropicClient, ClientConfig};
use futures::StreamExt;
use serde_json::json;

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let client = AnthropicClient::new(ClientConfig::default());
let mut events = client.create_message_stream_json(json!({
    "model": std::env::var("ANTHROPIC_MODEL")?, "max_tokens": 1024,
    "messages": [{"role": "user", "content": "Hello"}]
})).await?;
while let Some(event) = events.next().await {
    let event = event?;
    println!("{:?}: {}", event.event, event.data);
}
# Ok(()) }
```

OpenAI exposes `chat_completion_stream` and `create_response_stream`, plus their
`_json` counterparts. Anthropic exposes `create_message_stream` and its `_json`
counterpart. Each returns `EventStream`, a stream of `Result<ServerEvent, Error>`.
Events retain complete native JSON: text, tool-argument fragments, thinking,
usage, and lifecycle events. Callers accumulate deltas if they need a completed
message. Unknown event types are preserved. Dropping the stream cancels reading.
Streaming methods set `stream: true`; generation methods returning JSON set it
to `false` regardless of the input flag.

The parser handles split UTF-8, LF/CRLF/CR line endings, multiline data and
comments. OpenAI `[DONE]` ends chat streams; Responses and Anthropic terminal
events are delivered before the stream closes. HTTP failures retain their status
and response body. Provider error events, invalid JSON, unexpected content types,
and streams ending before a terminal event surface as errors. Events are limited
to 16 MiB. `response.incomplete` is delivered for callers to inspect, not treated
as a transport failure.

Both providers expose `get_json`, `post_json`, `delete_json`, and `post_stream`
for additional JSON endpoints such as models, stored responses, and batches.
Paths are relative to the configured API root and start with `/`. Query strings
may be included. These are low-level methods: supply provider-valid bodies and
handle pagination. Binary uploads/downloads, audio, image generation and realtime
WebSocket APIs are outside these orchestration clients' scope.

## API references

- [OpenAI Chat API](https://developers.openai.com/api/reference/cli/resources/chat)
- [OpenAI Responses API](https://developers.openai.com/api/reference/cli/resources/responses/methods/create)
- [Anthropic Messages API](https://platform.claude.com/docs/en/api/messages/create)
- [Anthropic streaming](https://platform.claude.com/docs/en/build-with-claude/streaming)
- [Anthropic token counting](https://platform.claude.com/docs/en/api/messages/count_tokens)

Tests use local HTTP servers with synthetic credentials and responses. They do
not require provider accounts or make billable requests.
