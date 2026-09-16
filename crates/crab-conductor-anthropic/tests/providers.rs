use crab_conductor_anthropic::messages::{Message, MessageRequest, Role, TokenCountRequest};
use crab_conductor_anthropic::{AnthropicClient, AnthropicError, ClientConfig};
use crab_conductor_openai::chat::{ChatCompletionRequest, ChatMessage, Role as OpenAIRole};
use crab_conductor_openai::responses::ResponseRequest;
use crab_conductor_openai::{ClientConfig as OpenAIConfig, OpenAIClient};
use futures::StreamExt;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};

// A single-request HTTP server captures the real wire request and fragments its response.
async fn mock(
    status: u16,
    content_type: &str,
    body: &str,
) -> (String, JoinHandle<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/", listener.local_addr().unwrap());
    let response = format!(
        "HTTP/1.1 {status} Test\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        let header_end = loop {
            let mut buf = [0; 2048];
            let read = socket.read(&mut buf).await.unwrap();
            assert!(read > 0);
            bytes.extend_from_slice(&buf[..read]);
            if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
        };
        let headers = String::from_utf8(bytes[..header_end].to_vec()).unwrap();
        let length = headers
            .lines()
            .find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        while bytes.len() < header_end + length {
            let mut buf = [0; 2048];
            let read = socket.read(&mut buf).await.unwrap();
            assert!(read > 0);
            bytes.extend_from_slice(&buf[..read]);
        }
        let body = if length == 0 {
            Value::Null
        } else {
            serde_json::from_slice(&bytes[header_end..header_end + length]).unwrap()
        };
        for chunk in response.as_bytes().chunks(7) {
            if socket.write_all(chunk).await.is_err() {
                break;
            }
            tokio::task::yield_now().await;
        }
        (headers.to_lowercase(), body)
    });
    (url, task)
}

fn openai(url: String) -> OpenAIClient {
    let mut config = OpenAIConfig::new("test-openai").with_base_url(url);
    config.organization = Some("org-test".into());
    OpenAIClient::new(config)
}

fn anthropic(url: String) -> AnthropicClient {
    AnthropicClient::new(
        ClientConfig::new("test-anthropic")
            .with_base_url(url)
            .with_beta("test-beta"),
    )
}

#[tokio::test]
async fn openai_chat_auth_and_transport_override() {
    let response = json!({"id":"chat_1","object":"chat.completion","created":1,"model":"test","choices":[{"index":0,"message":{"role":"assistant","content":null,"tool_calls":[{"id":"call_1","type":"function","function":{"name":"lookup","arguments":"{}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":2,"completion_tokens":3,"total_tokens":5}});
    let (url, server) = mock(200, "application/json", &response.to_string()).await;
    let mut request = ChatCompletionRequest::new(
        "test",
        vec![ChatMessage::new(OpenAIRole::Developer, "Be concise")],
    );
    request.stream = Some(true);
    let result = openai(url).chat_completion(request).await.unwrap();
    assert_eq!(
        result.choices[0].message.tool_calls.as_ref().unwrap()[0].id,
        "call_1"
    );
    assert_eq!(result.usage.unwrap().total_tokens, 5);
    let (headers, body) = server.await.unwrap();
    assert!(headers.starts_with("post /v1/chat/completions "));
    assert!(headers.contains("authorization: bearer test-openai"));
    assert!(headers.contains("openai-organization: org-test"));
    assert_eq!(body["stream"], false);
    assert_eq!(body["messages"][0]["role"], "developer");
}

#[tokio::test]
async fn openai_native_multimodal_and_structured_output_are_preserved() {
    let (url, server) = mock(200, "application/json", "{\"choices\":[]}").await;
    let request = json!({"model":"test","messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,abc"}}]}],"max_completion_tokens":1024,"response_format":{"type":"json_schema","json_schema":{"name":"answer","strict":true,"schema":{"type":"object"}}}});
    openai(url)
        .chat_completion_json(request.clone())
        .await
        .unwrap();
    let (_, body) = server.await.unwrap();
    for key in ["messages", "max_completion_tokens", "response_format"] {
        assert_eq!(body[key], request[key]);
    }
}

#[tokio::test]
async fn responses_preserve_tools_reasoning_and_usage() {
    let response = json!({"id":"resp_1","model":"test","status":"completed","output":[{"type":"reasoning","encrypted_content":"opaque"},{"type":"message","content":[{"type":"output_text","text":"hello"}]},{"type":"function_call","call_id":"call_1","name":"lookup","arguments":"{}"}],"usage":{"input_tokens":1,"output_tokens":2},"future_field":true});
    let (url, server) = mock(200, "application/json", &response.to_string()).await;
    let mut request = ResponseRequest::new("test", "hello");
    request
        .options
        .insert("previous_response_id".into(), json!("resp_previous"));
    let result = openai(url).create_response(request).await.unwrap();
    assert_eq!(result.output_text(), "hello");
    assert_eq!(result.output[0]["encrypted_content"], "opaque");
    assert_eq!(result.extra["future_field"], true);
    let (headers, body) = server.await.unwrap();
    assert!(headers.starts_with("post /v1/responses "));
    assert_eq!(body["previous_response_id"], "resp_previous");
}

#[tokio::test]
async fn anthropic_auth_system_tools_and_thinking_roundtrip() {
    let response = json!({"id":"msg_1","type":"message","role":"assistant","model":"test","content":[{"type":"thinking","thinking":"analysis","signature":"signed"},{"type":"text","text":"hello"},{"type":"tool_use","id":"tool_1","name":"lookup","input":{"q":"rust"}}],"stop_reason":"tool_use","stop_sequence":null,"usage":{"input_tokens":1,"output_tokens":2,"cache_read_input_tokens":3}});
    let (url, server) = mock(200, "application/json", &response.to_string()).await;
    let mut request = MessageRequest::new("test", vec![Message::new(Role::User, "hello")], 1024);
    request.system =
        Some(json!([{"type":"text","text":"Be concise","cache_control":{"type":"ephemeral"}}]));
    request.options.insert(
        "tools".into(),
        json!([{"name":"lookup","input_schema":{"type":"object"}}]),
    );
    let result = anthropic(url).create_message(request).await.unwrap();
    assert_eq!(result.output_text(), "hello");
    assert_eq!(result.usage["cache_read_input_tokens"], 3);
    let next = result.into_message();
    assert_eq!(next.content[0]["signature"], "signed");
    assert_eq!(next.content[2]["id"], "tool_1");
    let (headers, body) = server.await.unwrap();
    assert!(headers.starts_with("post /v1/messages "));
    assert!(headers.contains("x-api-key: test-anthropic"));
    assert!(headers.contains("anthropic-version: 2023-06-01"));
    assert!(headers.contains("anthropic-beta: test-beta"));
    assert!(!headers.contains("authorization:"));
    assert_eq!(body["max_tokens"], 1024);
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["tools"][0]["name"], "lookup");
}

#[tokio::test]
async fn token_count_has_no_generation_options() {
    let (url, server) = mock(200, "application/json", "{\"input_tokens\":42}").await;
    let request = TokenCountRequest::new(
        "test",
        vec![Message::new(
            Role::User,
            json!([{"type":"tool_result","tool_use_id":"tool_1","content":"result"}]),
        )],
    );
    assert_eq!(
        anthropic(url)
            .count_tokens(request)
            .await
            .unwrap()
            .input_tokens,
        42
    );
    let (headers, body) = server.await.unwrap();
    assert!(headers.starts_with("post /v1/messages/count_tokens "));
    assert!(body.get("max_tokens").is_none());
    assert!(body.get("stream").is_none());
}

#[tokio::test]
async fn chat_stream_preserves_tool_fragments_and_usage() {
    let body = ": ping\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"你好\",\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\"}}]}}]}\r\n\r\ndata: {\"choices\":[],\"usage\":{\"total_tokens\":5}}\n\ndata: [DONE]\n\n";
    let (url, server) = mock(200, "text/event-stream; charset=utf-8", body).await;
    let mut stream = openai(url).chat_completion_stream_json(json!({"model":"test","messages":[],"stream":false,"stream_options":{"include_usage":true}})).await.unwrap();
    let first = stream.next().await.unwrap().unwrap();
    assert_eq!(first.data["choices"][0]["delta"]["content"], "你好");
    assert_eq!(
        first.data["choices"][0]["delta"]["tool_calls"][0]["function"]["arguments"],
        "{"
    );
    assert_eq!(
        stream.next().await.unwrap().unwrap().data["usage"]["total_tokens"],
        5
    );
    assert!(stream.next().await.is_none());
    let (headers, body) = server.await.unwrap();
    assert!(headers.contains("accept: text/event-stream"));
    assert_eq!(body["stream"], true);
    assert_eq!(body["stream_options"]["include_usage"], true);
}

#[tokio::test]
async fn anthropic_stream_preserves_events_and_stops() {
    let body = "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{}\"}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
    let (url, server) = mock(200, "text/event-stream", body).await;
    let mut stream = anthropic(url)
        .create_message_stream(MessageRequest::new("test", vec![], 32))
        .await
        .unwrap();
    let first = stream.next().await.unwrap().unwrap();
    assert_eq!(first.event.as_deref(), Some("content_block_delta"));
    assert_eq!(first.data["delta"]["partial_json"], "{}");
    assert_eq!(
        stream.next().await.unwrap().unwrap().data["type"],
        "message_stop"
    );
    assert!(stream.next().await.is_none());
    server.await.unwrap();
}

#[tokio::test]
async fn responses_stream_terminal_event_is_delivered() {
    let (url, server) = mock(200, "text/event-stream", "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"usage\":{\"output_tokens\":7}}}\n\n").await;
    let mut stream = openai(url)
        .create_response_stream(ResponseRequest::new("test", "hello"))
        .await
        .unwrap();
    assert_eq!(
        stream.next().await.unwrap().unwrap().data["response"]["usage"]["output_tokens"],
        7
    );
    assert!(stream.next().await.is_none());
    server.await.unwrap();
}

#[tokio::test]
async fn http_errors_preserve_status_and_body_for_both_clients() {
    for is_anthropic in [false, true] {
        let (url, server) = mock(
            429,
            "application/json",
            "{\"error\":{\"message\":\"slow down\"}}",
        )
        .await;
        let error = if is_anthropic {
            anthropic(url)
                .create_message_json(json!({}))
                .await
                .unwrap_err()
        } else {
            openai(url)
                .chat_completion_json(json!({}))
                .await
                .unwrap_err()
        };
        match error {
            AnthropicError::ApiError { status, message } => {
                assert_eq!(status, 429);
                assert!(message.contains("slow down"));
            }
            _ => panic!("wrong error"),
        }
        server.await.unwrap();
    }
}

#[tokio::test]
async fn streaming_errors_malformed_json_and_truncation_are_reported() {
    for body in [
        "event: error\ndata: {\"type\":\"error\",\"error\":{\"message\":\"overloaded\"}}\n\n",
        "data: not-json\n\n",
        "data: {\"type\":\"message_start\"}\n\n",
        "event: response.failed\ndata: {\"type\":\"response.failed\",\"response\":{\"error\":{\"message\":\"failed\"}}}\n\n",
    ] {
        let (url, server) = mock(200, "text/event-stream", body).await;
        let mut stream = anthropic(url)
            .create_message_stream_json(json!({}))
            .await
            .unwrap();
        let mut errors = 0;
        while let Some(event) = stream.next().await {
            if event.is_err() {
                errors += 1;
            }
        }
        assert_eq!(errors, 1);
        server.await.unwrap();
    }
}

#[tokio::test]
async fn streaming_rejects_json_responses_and_http_errors() {
    for status in [200, 401] {
        let (url, server) = mock(status, "application/json", "{}").await;
        assert!(
            openai(url)
                .chat_completion_stream_json(json!({}))
                .await
                .is_err()
        );
        server.await.unwrap();
    }
}

#[test]
fn config_debug_redacts_credentials() {
    assert!(!format!("{:?}", ClientConfig::new("secret-anthropic")).contains("secret-anthropic"));
    assert!(!format!("{:?}", OpenAIConfig::new("secret-openai")).contains("secret-openai"));
}

#[tokio::test]
async fn embeddings_support_float_vectors_and_native_base64() {
    use crab_conductor_openai::embeddings::EmbeddingRequest;
    let (url, server) = mock(200, "application/json", r#"{"object":"list","model":"test","data":[{"index":0,"object":"embedding","embedding":[0.1,0.2]}],"usage":{"prompt_tokens":2,"total_tokens":2}}"#).await;
    let result = openai(url)
        .create_embedding(EmbeddingRequest::new("test", vec!["hello".into()]))
        .await
        .unwrap();
    assert_eq!(result.data[0].embedding, vec![0.1, 0.2]);
    let (headers, body) = server.await.unwrap();
    assert!(headers.starts_with("post /v1/embeddings "));
    assert_eq!(body["input"], json!(["hello"]));

    let (url, server) = mock(
        200,
        "application/json",
        r#"{"data":[{"embedding":"AAAAAA=="}]}"#,
    )
    .await;
    let result = openai(url)
        .create_embedding_json(json!({"model":"test","input":[[1,2]],"encoding_format":"base64"}))
        .await
        .unwrap();
    assert_eq!(result["data"][0]["embedding"], "AAAAAA==");
    let (_, body) = server.await.unwrap();
    assert_eq!(body["input"], json!([[1, 2]]));
    assert_eq!(body["encoding_format"], "base64");
}

#[tokio::test]
async fn native_get_delete_and_custom_http_headers() {
    let (url, server) = mock(200, "application/json", r#"{"data":[]}"#).await;
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert("OpenAI-Project", "project-test".parse().unwrap());
    let http = reqwest::Client::builder()
        .default_headers(headers)
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    let client = OpenAIClient::with_http_client(OpenAIConfig::new("test").with_base_url(url), http);
    client.get_json("/models?limit=1").await.unwrap();
    let (headers, _) = server.await.unwrap();
    assert!(headers.starts_with("get /v1/models?limit=1 "));
    assert!(headers.contains("openai-project: project-test"));
    assert!(client.get_json("https://example.com").await.is_err());

    let (url, server) = mock(200, "application/json", r#"{"deleted":true}"#).await;
    assert_eq!(
        anthropic(url)
            .delete_json("/messages/batches/batch_1")
            .await
            .unwrap()["deleted"],
        true
    );
    assert!(
        server
            .await
            .unwrap()
            .0
            .starts_with("delete /v1/messages/batches/batch_1 ")
    );
}
