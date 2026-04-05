// SPDX-License-Identifier: MIT
// Copyright (c) 2026 eunomia-bpf org.

use super::{Analyzer, AnalyzerError};
use crate::framework::core::Event;
use crate::framework::runners::EventStream;
use async_trait::async_trait;
use futures::stream::StreamExt;
use serde_json::{json, Value};

/// Tool Call Extractor Analyzer that parses HTTP responses from LLM APIs
/// and emits structured tool call events with source="tool_call".
///
/// Supports both Anthropic (`tool_use` content blocks) and OpenAI
/// (`tool_calls` array / legacy `function_call`) response formats.
pub struct ToolCallExtractor;

impl ToolCallExtractor {
    pub fn new() -> Self {
        Self
    }

    /// Extract tool calls from an http_parser response event.
    /// Returns a Vec of tool_call events (one per tool invocation).
    fn extract_tool_calls(event: &Event) -> Vec<Event> {
        let data = &event.data;

        // Only process HTTP responses
        let message_type = match data.get("message_type").and_then(|v| v.as_str()) {
            Some("response") => "response",
            _ => return vec![],
        };
        let _ = message_type;

        // Parse body
        let body_str = match data.get("body").and_then(|v| v.as_str()) {
            Some(s) => s,
            None => return vec![],
        };
        let body: Value = match serde_json::from_str(body_str) {
            Ok(v) => v,
            Err(_) => return vec![],
        };

        let mut tool_events = Vec::new();

        // Anthropic format: content[] with type="tool_use"
        if let Some(content) = body.get("content").and_then(|v| v.as_array()) {
            for block in content {
                if block.get("type").and_then(|v| v.as_str()) == Some("tool_use") {
                    let tool_data = json!({
                        "format": "anthropic",
                        "tool_id": block.get("id"),
                        "tool_name": block.get("name"),
                        "tool_input": block.get("input"),
                    });
                    tool_events.push(Event::new_with_timestamp(
                        event.timestamp,
                        "tool_call".to_string(),
                        event.pid,
                        event.comm.clone(),
                        tool_data,
                    ));
                }
            }
        }

        // OpenAI format: choices[].message.tool_calls[]
        if let Some(choices) = body.get("choices").and_then(|v| v.as_array()) {
            for choice in choices {
                if let Some(tool_calls) = choice
                    .get("message")
                    .and_then(|m| m.get("tool_calls"))
                    .and_then(|v| v.as_array())
                {
                    for tc in tool_calls {
                        let function = tc.get("function");
                        let tool_data = json!({
                            "format": "openai",
                            "tool_id": tc.get("id"),
                            "tool_name": function.and_then(|f| f.get("name")),
                            "tool_input": function
                                .and_then(|f| f.get("arguments"))
                                .and_then(|a| a.as_str())
                                .and_then(|s| serde_json::from_str::<Value>(s).ok()),
                        });
                        tool_events.push(Event::new_with_timestamp(
                            event.timestamp,
                            "tool_call".to_string(),
                            event.pid,
                            event.comm.clone(),
                            tool_data,
                        ));
                    }
                }

                // OpenAI legacy: choices[].message.function_call
                if let Some(fc) = choice
                    .get("message")
                    .and_then(|m| m.get("function_call"))
                {
                    let tool_data = json!({
                        "format": "openai_legacy",
                        "tool_id": null,
                        "tool_name": fc.get("name"),
                        "tool_input": fc
                            .get("arguments")
                            .and_then(|a| a.as_str())
                            .and_then(|s| serde_json::from_str::<Value>(s).ok()),
                    });
                    tool_events.push(Event::new_with_timestamp(
                        event.timestamp,
                        "tool_call".to_string(),
                        event.pid,
                        event.comm.clone(),
                        tool_data,
                    ));
                }
            }
        }

        tool_events
    }
}

#[async_trait]
impl Analyzer for ToolCallExtractor {
    async fn process(&mut self, stream: EventStream) -> Result<EventStream, AnalyzerError> {
        let processed_stream = stream.flat_map(move |event| {
            let mut events = vec![event.clone()];

            if event.source == "http_parser" {
                let tool_events = Self::extract_tool_calls(&event);
                events.extend(tool_events);
            }

            futures::stream::iter(events)
        });

        Ok(Box::pin(processed_stream))
    }

    fn name(&self) -> &str {
        "ToolCallExtractor"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::stream;

    fn make_http_response_event(body: Value) -> Event {
        let data = json!({
            "message_type": "response",
            "status_code": 200,
            "headers": {
                "content-type": "application/json"
            },
            "body": serde_json::to_string(&body).unwrap(),
        });
        Event::new("http_parser".to_string(), 1234, "python".to_string(), data)
    }

    #[tokio::test]
    async fn test_extracts_anthropic_tool_use() {
        let mut analyzer = ToolCallExtractor::new();

        let body = json!({
            "id": "msg_123",
            "type": "message",
            "role": "assistant",
            "content": [
                {"type": "text", "text": "Let me check the weather."},
                {
                    "type": "tool_use",
                    "id": "toolu_abc",
                    "name": "get_weather",
                    "input": {"location": "San Francisco"}
                }
            ]
        });

        let event = make_http_response_event(body);
        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        assert_eq!(collected.len(), 2);
        assert_eq!(collected[0].source, "http_parser");
        assert_eq!(collected[1].source, "tool_call");
        assert_eq!(collected[1].data["format"], "anthropic");
        assert_eq!(collected[1].data["tool_name"], "get_weather");
        assert_eq!(collected[1].data["tool_id"], "toolu_abc");
        assert_eq!(collected[1].data["tool_input"]["location"], "San Francisco");
    }

    #[tokio::test]
    async fn test_extracts_openai_tool_calls() {
        let mut analyzer = ToolCallExtractor::new();

        let body = json!({
            "id": "chatcmpl-123",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "tool_calls": [
                        {
                            "id": "call_abc",
                            "type": "function",
                            "function": {
                                "name": "get_weather",
                                "arguments": "{\"location\":\"NYC\"}"
                            }
                        },
                        {
                            "id": "call_def",
                            "type": "function",
                            "function": {
                                "name": "get_time",
                                "arguments": "{\"timezone\":\"EST\"}"
                            }
                        }
                    ]
                }
            }]
        });

        let event = make_http_response_event(body);
        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        // Original + 2 tool calls
        assert_eq!(collected.len(), 3);
        assert_eq!(collected[1].source, "tool_call");
        assert_eq!(collected[1].data["tool_name"], "get_weather");
        assert_eq!(collected[1].data["tool_input"]["location"], "NYC");
        assert_eq!(collected[2].data["tool_name"], "get_time");
    }

    #[tokio::test]
    async fn test_extracts_openai_legacy_function_call() {
        let mut analyzer = ToolCallExtractor::new();

        let body = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "function_call": {
                        "name": "search",
                        "arguments": "{\"query\":\"rust async\"}"
                    }
                }
            }]
        });

        let event = make_http_response_event(body);
        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        assert_eq!(collected.len(), 2);
        assert_eq!(collected[1].source, "tool_call");
        assert_eq!(collected[1].data["format"], "openai_legacy");
        assert_eq!(collected[1].data["tool_name"], "search");
    }

    #[tokio::test]
    async fn test_no_tool_calls_in_response() {
        let mut analyzer = ToolCallExtractor::new();

        let body = json!({
            "id": "msg_123",
            "content": [
                {"type": "text", "text": "Hello!"}
            ]
        });

        let event = make_http_response_event(body);
        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        assert_eq!(collected.len(), 1);
        assert_eq!(collected[0].source, "http_parser");
    }

    #[tokio::test]
    async fn test_passes_through_non_http_events() {
        let mut analyzer = ToolCallExtractor::new();

        let event = Event::new("process".to_string(), 5678, "nanobot".to_string(), json!({"type": "exec"}));
        let input: EventStream = Box::pin(stream::iter(vec![event]));
        let output = analyzer.process(input).await.unwrap();
        let collected: Vec<_> = output.collect().await;

        assert_eq!(collected.len(), 1);
        assert_eq!(collected[0].source, "process");
    }
}
