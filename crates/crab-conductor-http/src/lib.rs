//! Shared transport. Streams preserve complete provider events, including tool and usage deltas.
use futures::{Stream, StreamExt};
use reqwest::{RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::pin::Pin;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("API error ({status}): {message}")]
    ApiError { status: u16, message: String },
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Stream error: {0}")]
    Stream(String),
    #[error("Other error: {0}")]
    Other(String),
}

pub type EventStream = Pin<Box<dyn Stream<Item = Result<ServerEvent, ApiError>> + Send>>;

#[derive(Debug, Clone)]
pub struct ServerEvent {
    pub event: Option<String>,
    pub data: Value,
}

pub async fn checked_response(request: RequestBuilder) -> Result<Response, ApiError> {
    let response = request.send().await?;
    let status = response.status();
    if !status.is_success() {
        return Err(ApiError::ApiError {
            status: status.as_u16(),
            message: response.text().await?,
        });
    }
    Ok(response)
}

pub async fn execute<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, ApiError> {
    Ok(checked_response(request).await?.json().await?)
}

/// Keep the requested transport consistent with the return type.
pub fn streaming_body(mut body: Value, stream: bool) -> Result<Value, ApiError> {
    let object = body
        .as_object_mut()
        .ok_or_else(|| ApiError::Other("request must be a JSON object".into()))?;
    object.insert("stream".into(), stream.into());
    if !stream {
        object.remove("stream_options");
    }
    Ok(body)
}

/// Byte-oriented parsing retains incomplete UTF-8 and lines across network chunks.
#[derive(Default)]
struct Decoder {
    line: Vec<u8>,
    event: Option<String>,
    data: Vec<String>,
    size: usize,
    after_cr: bool,
}

impl Decoder {
    fn push(&mut self, byte: u8) -> Result<Option<(Option<String>, String)>, ApiError> {
        self.size += 1;
        if self.size > 16 * 1024 * 1024 {
            return Err(ApiError::Stream("SSE event exceeds 16 MiB".into()));
        }
        if self.after_cr && byte == b'\n' {
            self.after_cr = false;
            return Ok(None);
        }
        self.after_cr = byte == b'\r';
        if byte != b'\r' && byte != b'\n' {
            self.line.push(byte);
            return Ok(None);
        }
        let line = String::from_utf8(std::mem::take(&mut self.line))
            .map_err(|e| ApiError::Stream(e.to_string()))?;
        if line.is_empty() {
            self.size = 0;
            let event = self.event.take();
            if self.data.is_empty() {
                return Ok(None);
            }
            return Ok(Some((event, std::mem::take(&mut self.data).join("\n"))));
        }
        let (field, value) = line.split_once(':').unwrap_or((&line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => self.event = Some(value.into()),
            "data" => self.data.push(value.into()),
            _ => {}
        }
        Ok(None)
    }
}

pub async fn stream(request: RequestBuilder) -> Result<EventStream, ApiError> {
    let response = checked_response(request.header("Accept", "text/event-stream")).await?;
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("text/event-stream")
    {
        return Err(ApiError::Stream(format!(
            "expected text/event-stream, received {content_type}"
        )));
    }
    Ok(Box::pin(async_stream::try_stream! {
        let mut bytes = response.bytes_stream();
        let mut decoder = Decoder::default();
        while let Some(chunk) = bytes.next().await {
            for byte in chunk? {
                if let Some((event, data)) = decoder.push(byte)? {
                    if data.trim() == "[DONE]" { return; }
                    let data: Value = serde_json::from_str(&data)?;
                    let kind = event.as_deref().or_else(|| data.get("type").and_then(Value::as_str));
                    if kind == Some("error") || kind == Some("response.failed") || data.get("error").is_some_and(|v| !v.is_null()) {
                        Err(ApiError::Stream(data.to_string()))?;
                    }
                    let terminal = matches!(kind, Some("message_stop" | "response.completed" | "response.incomplete"));
                    yield ServerEvent { event, data };
                    if terminal { return; }
                }
            }
        }
        Err(ApiError::Stream("stream ended before its terminal event".into()))?;
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragmented_utf8_multiline_comments_and_line_endings() {
        let mut decoder = Decoder::default();
        let mut events = Vec::new();
        for byte in
            ": ping\r\nevent: delta\r\ndata: {\r\ndata: \"text\": \"你好\"}\r\n\r\ndata: [DONE]\n\n"
                .bytes()
        {
            if let Some(event) = decoder.push(byte).unwrap() {
                events.push(event);
            }
        }
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].0.as_deref(), Some("delta"));
        assert_eq!(
            serde_json::from_str::<Value>(&events[0].1).unwrap()["text"],
            "你好"
        );
        assert_eq!(events[1], (None, "[DONE]".into()));
    }
}
