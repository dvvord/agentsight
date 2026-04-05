// SPDX-License-Identifier: MIT
// Copyright (c) 2026 eunomia-bpf org.

use super::{Analyzer, AnalyzerError};
use crate::framework::core::Event;
use crate::framework::runners::EventStream;
use async_trait::async_trait;
use futures::stream::StreamExt;
use serde_json::{json, Value};

/// Known LLM API endpoint path prefixes
const LLM_API_PATHS: &[&str] = &[
    "/v1/messages",          // Anthropic
    "/v1/chat/completions",  // OpenAI
    "/chat/completions",     // OpenAI (without /v1)
    "/api/chat",             // Ollama
    "/api/generate",         // Ollama
];

/// Prompt Extractor Analyzer that parses HTTP requests to LLM API endpoints
/// and emits structured prompt events with source="prompt".
///
/// This analyzer processes events from `http_parser` source, checks if the
/// request targets a known LLM API endpoint, and extracts the messages,
/// model, and tools from the request body.
pub struct PromptExtractor;

impl PromptExtractor {
    pub fn new() -> Self {
        Self
    }

    /// Check if an HTTP path targets a known LLM API endpoint
    fn is_llm_endpoint(path: &str) -> bool {
        LLM_API_PATHS.iter().any(|prefix| path.starts_with(prefix))
    }

    /// Try to extract prompt data from an http_parser event.
    /// Returns Some(prompt_event) if successful, None otherwise.
    fn extract_prompt(event: &Event) -> Option<Event> {
        let data = &event.data;

        // Only process HTTP requests
        let message_type = data.get("message_type").and_then(|v| v.as_str())?;
        if message_type != "request" {
            return None;
        }

        let method = data.get("method").and_then(|v| v.as_str())?;
        if method != "POST" {
            return None;
        }

        let path = data.get("path").and_then(|v| v.as_str())?;
        if !Self::is_llm_endpoint(path) {
            return None;
        }

        // Parse the request body as JSON
        let body_str = data.get("body").and_then(|v| v.as_str())?;
        let body: Value = serde_json::from_str(body_str).ok()?;

        // Extract relevant fields
        let messages = body.get("messages");
        let model = body.get("model");
        let tools = body.get("tools");
        let temperature = body.get("temperature");
        let system = body.get("system"); // Anthropic puts system separately
        let stream = body.get("stream");
        let max_tokens = body.get("max_tokens").or_else(|| body.get("max_completion_tokens"));

        let mut prompt_data = json!({
            "endpoint": path,
        });

        if let Some(m) = messages {
            prompt_data["messages"] = m.clone();
        }
        if let Some(m) = model {
            prompt_data["model"] = m.clone();
        }
        if let Some(t) = tools {
            prompt_data["tools"] = t.clone();
        }
        if let Some(t) = temperature {
            prompt_data["temperature"] = t.clone();
        }
        if let Some(s) = system {
            prompt_data["system"] = s.clone();
        }
        if let Some(s) = stream {
            prompt_data["stream"] = s.clone();
        }
        if let Some(mt) = max_tokens {
            prompt_data["max_tokens"] = mt.clone();
        }

        Some(Event::new_with_timestamp(
            event.timestamp,
            "prompt".to_string(),
            event.pid,
            event.comm.clone(),
            prompt_data,
        ))
    }
}

#[async_trait]
impl Analyzer for PromptExtractor {
    async fn process(&mut self, stream: EventStream) -> Result<EventStream, AnalyzerError> {
        let processed_stream = stream.flat_map(move |event| {
            let mut events = vec![event.clone()];

            // Try to extract a prompt event from http_parser events
            if event.source == "http_parser" {
                if let Some(prompt_event) = Self::extract_prompt(&event) {
                    events.push(prompt_event);
                }
            }

            futures::stream::iter(events)
        });

        Ok(Box::pin(processed_stream))
    }

    fn name(&self) -> &str {
        "PromptExtractor"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::stream;

    fn make_http_request_event(path: &str, body: Value) -> Event {
        let data = json!({
            "message_type": "request",
            "method": "POST",
            "path": path,
            "headers": {
                "content-type": "application/json"
            },
            "body": serde_json::to_string(&body).unwrap(),
        });
        Event::new("http_parser".to_string(), 1234, "python".to_string(), data)
    }

    #[tokio::test]
    async fn test_extracts_anthropic_prompt() {
        let mut analyzer = PromptExtractor::new();

        let body = json!({
            "model": "claude-sonnet-4-20250514",
            "max_tokens": 1024,
            "system": "You are a helpful assistant.",
            "messages": [
                {"role": "user", "content": "Hello!"}
            ]
        });

        let event = make_http_request_event("/v1/messages", body);
        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        // Original event + extracted prompt event
        assert_eq!(collected.len(), 2);
        assert_eq!(collected[0].source, "http_parser");
        assert_eq!(collected[1].source, "prompt");
        assert_eq!(collected[1].data["model"], "claude-sonnet-4-20250514");
        assert_eq!(collected[1].data["system"], "You are a helpful assistant.");
        assert!(collected[1].data["messages"].is_array());
        assert_eq!(collected[1].data["endpoint"], "/v1/messages");
    }

    #[tokio::test]
    async fn test_extracts_openai_prompt() {
        let mut analyzer = PromptExtractor::new();

        let body = json!({
            "model": "gpt-4",
            "messages": [
                {"role": "system", "content": "You are helpful."},
                {"role": "user", "content": "Hi"}
            ],
            "tools": [
                {"type": "function", "function": {"name": "get_weather"}}
            ],
            "temperature": 0.7
        });

        let event = make_http_request_event("/v1/chat/completions", body);
        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        assert_eq!(collected.len(), 2);
        assert_eq!(collected[1].source, "prompt");
        assert_eq!(collected[1].data["model"], "gpt-4");
        assert!(collected[1].data["tools"].is_array());
        assert_eq!(collected[1].data["temperature"], 0.7);
    }

    #[tokio::test]
    async fn test_ignores_non_llm_endpoints() {
        let mut analyzer = PromptExtractor::new();

        let body = json!({"key": "value"});
        let event = make_http_request_event("/api/users", body);
        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        // Only the original event, no prompt extracted
        assert_eq!(collected.len(), 1);
        assert_eq!(collected[0].source, "http_parser");
    }

    #[tokio::test]
    async fn test_ignores_responses() {
        let mut analyzer = PromptExtractor::new();

        let data = json!({
            "message_type": "response",
            "status_code": 200,
            "body": "{\"id\": \"msg_123\"}",
        });
        let event = Event::new("http_parser".to_string(), 1234, "python".to_string(), data);

        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        assert_eq!(collected.len(), 1);
        assert_eq!(collected[0].source, "http_parser");
    }

    #[tokio::test]
    async fn test_passes_through_non_http_events() {
        let mut analyzer = PromptExtractor::new();

        let event = Event::new("process".to_string(), 1234, "nanobot".to_string(), json!({"type": "exec"}));
        let input: EventStream = Box::pin(stream::iter(vec![event.clone()]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        assert_eq!(collected.len(), 1);
        assert_eq!(collected[0].source, "process");
    }
}
