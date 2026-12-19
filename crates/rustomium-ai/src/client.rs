//! HTTP client for local Ollama and `OpenAI`-compatible chat providers.

use std::env;

use rustomium_core::AiProviderConfig;
use serde::{Deserialize, Serialize};

use crate::error::AiError;
use crate::prompt::{
    ChatMessage, PageContext, build_chat_messages, build_key_points_messages,
    build_summarize_messages, build_translate_messages,
};

/// Default maximum number of characters taken from a page excerpt in a prompt.
const DEFAULT_MAX_CONTEXT_CHARS: usize = 8_000;

/// Token usage and text returned by an AI provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiResponse {
    /// Assistant reply content.
    pub content: String,
    /// Model that produced the reply.
    pub model: String,
    /// Prompt token count, when reported by the provider.
    pub prompt_tokens: Option<u64>,
    /// Completion token count, when reported by the provider.
    pub completion_tokens: Option<u64>,
}

/// Async client for the configured AI provider.
#[derive(Debug, Clone)]
pub struct AiClient {
    http: reqwest::Client,
    config: AiProviderConfig,
    api_key_override: Option<String>,
}

#[derive(Debug, Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    stream: bool,
}

#[derive(Debug, Deserialize)]
struct OllamaMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
    model: Option<String>,
    message: Option<OllamaMessage>,
    prompt_eval_count: Option<u64>,
    eval_count: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoiceMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoice {
    message: OpenAiChoiceMessage,
}

#[derive(Debug, Deserialize)]
struct OpenAiUsage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OpenAiResponse {
    model: Option<String>,
    choices: Vec<OpenAiChoice>,
    usage: Option<OpenAiUsage>,
}

impl AiClient {
    /// Creates a client from the provider configuration in browser settings.
    #[must_use]
    pub fn new(config: AiProviderConfig) -> Self {
        Self {
            http: reqwest::Client::new(),
            config,
            api_key_override: None,
        }
    }

    /// Sets an explicit API key, overriding the environment variable named in the config.
    #[must_use]
    pub fn with_api_key(mut self, key: String) -> Self {
        self.api_key_override = Some(key);
        self
    }

    /// Sends a chat conversation to the configured provider.
    ///
    /// # Errors
    ///
    /// Returns [`AiError::EmptyPrompt`] when `messages` is empty or contains only blank content,
    /// [`AiError::MissingApiKey`] when an `OpenAI`-compatible provider has no API key,
    /// [`AiError::Http`] for transport failures, [`AiError::ProviderError`] for non-success
    /// statuses, and [`AiError::InvalidResponse`] when the provider JSON is malformed.
    pub async fn chat(&self, messages: &[ChatMessage]) -> Result<AiResponse, AiError> {
        if messages.is_empty()
            || messages
                .iter()
                .all(|message| message.content.trim().is_empty())
        {
            return Err(AiError::EmptyPrompt);
        }

        match &self.config {
            AiProviderConfig::Ollama { endpoint, model } => {
                self.chat_ollama(endpoint, model, messages).await
            }
            AiProviderConfig::OpenAiCompatible {
                endpoint,
                model,
                api_key_env,
            } => {
                self.chat_openai(endpoint, model, api_key_env, messages)
                    .await
            }
        }
    }

    /// Asks the provider to summarize the current page.
    ///
    /// # Errors
    ///
    /// Returns an [`AiError`] if the request fails or the provider response is invalid.
    pub async fn summarize_page(&self, page: &PageContext) -> Result<AiResponse, AiError> {
        let messages = build_summarize_messages(page, DEFAULT_MAX_CONTEXT_CHARS);
        self.chat(&messages).await
    }

    /// Asks the provider to extract the key points from the current page.
    ///
    /// # Errors
    ///
    /// Returns an [`AiError`] if the request fails or the provider response is invalid.
    pub async fn extract_key_points(&self, page: &PageContext) -> Result<AiResponse, AiError> {
        let messages = build_key_points_messages(page, DEFAULT_MAX_CONTEXT_CHARS);
        self.chat(&messages).await
    }

    /// Asks the provider to translate the current page into `target_lang`.
    ///
    /// # Errors
    ///
    /// Returns [`AiError::EmptyPrompt`] when `target_lang` is blank, or another [`AiError`] if the
    /// request fails or the provider response is invalid.
    pub async fn translate_page(
        &self,
        page: &PageContext,
        target_lang: &str,
    ) -> Result<AiResponse, AiError> {
        if target_lang.trim().is_empty() {
            return Err(AiError::EmptyPrompt);
        }
        let messages = build_translate_messages(page, target_lang, DEFAULT_MAX_CONTEXT_CHARS);
        self.chat(&messages).await
    }

    /// Asks a follow-up question, optionally grounded in page context and prior history.
    ///
    /// # Errors
    ///
    /// Returns [`AiError::EmptyPrompt`] when `question` is blank, or another [`AiError`] if the
    /// request fails or the provider response is invalid.
    pub async fn chat_with_page(
        &self,
        page: Option<&PageContext>,
        history: &[ChatMessage],
        question: &str,
    ) -> Result<AiResponse, AiError> {
        if question.trim().is_empty() {
            return Err(AiError::EmptyPrompt);
        }
        let messages = build_chat_messages(page, history, question, DEFAULT_MAX_CONTEXT_CHARS);
        self.chat(&messages).await
    }

    async fn chat_ollama(
        &self,
        endpoint: &str,
        model: &str,
        messages: &[ChatMessage],
    ) -> Result<AiResponse, AiError> {
        let url = format!("{}/api/chat", endpoint.trim_end_matches('/'));
        let request = ChatRequest {
            model,
            messages,
            stream: false,
        };
        let response = self.http.post(url).json(&request).send().await?;
        let body = read_success_body(response).await?;
        let parsed: OllamaResponse = serde_json::from_str(&body)
            .map_err(|error| AiError::InvalidResponse(error.to_string()))?;

        let content = parsed
            .message
            .and_then(|message| message.content)
            .ok_or_else(|| AiError::InvalidResponse("missing message content".to_owned()))?;

        Ok(AiResponse {
            content,
            model: parsed.model.unwrap_or_else(|| model.to_owned()),
            prompt_tokens: parsed.prompt_eval_count,
            completion_tokens: parsed.eval_count,
        })
    }

    async fn chat_openai(
        &self,
        endpoint: &str,
        model: &str,
        api_key_env: &str,
        messages: &[ChatMessage],
    ) -> Result<AiResponse, AiError> {
        let api_key = self.resolve_api_key(api_key_env)?;
        let url = openai_chat_url(endpoint);
        let request = ChatRequest {
            model,
            messages,
            stream: false,
        };
        let response = self
            .http
            .post(url)
            .bearer_auth(api_key)
            .json(&request)
            .send()
            .await?;
        let body = read_success_body(response).await?;
        let parsed: OpenAiResponse = serde_json::from_str(&body)
            .map_err(|error| AiError::InvalidResponse(error.to_string()))?;

        let content = parsed
            .choices
            .into_iter()
            .next()
            .and_then(|choice| choice.message.content)
            .ok_or_else(|| AiError::InvalidResponse("missing choice message content".to_owned()))?;

        let (prompt_tokens, completion_tokens) = parsed.usage.map_or((None, None), |usage| {
            (usage.prompt_tokens, usage.completion_tokens)
        });

        Ok(AiResponse {
            content,
            model: parsed.model.unwrap_or_else(|| model.to_owned()),
            prompt_tokens,
            completion_tokens,
        })
    }

    fn resolve_api_key(&self, api_key_env: &str) -> Result<String, AiError> {
        let key = self
            .api_key_override
            .clone()
            .or_else(|| env::var(api_key_env).ok())
            .filter(|value| !value.trim().is_empty())
            .ok_or(AiError::MissingApiKey)?;
        Ok(key)
    }
}

fn openai_chat_url(endpoint: &str) -> String {
    let base = endpoint.trim_end_matches('/');
    if base.ends_with("/v1/chat/completions") {
        base.to_owned()
    } else if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

async fn read_success_body(response: reqwest::Response) -> Result<String, AiError> {
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        return Err(AiError::ProviderError {
            status: status.as_u16(),
            body,
        });
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use rustomium_core::AiProviderConfig;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    use super::{AiClient, openai_chat_url};
    use crate::error::AiError;
    use crate::prompt::{ChatMessage, ChatRole, PageContext};

    struct MockResponse {
        status: u16,
        body: String,
    }

    #[derive(Debug)]
    struct CapturedRequest {
        method: String,
        path: String,
        headers: HashMap<String, String>,
        body: String,
    }

    async fn spawn_mock_server(response: MockResponse) -> (String, JoinHandle<CapturedRequest>) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock listener");
        let address = listener.local_addr().expect("mock listener address");
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept connection");
            let request = read_request(&mut stream).await;

            let reason = if response.status == 200 {
                "OK"
            } else {
                "Mock Error"
            };
            let reply = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response.status,
                reason,
                response.body.len(),
                response.body
            );
            stream
                .write_all(reply.as_bytes())
                .await
                .expect("write response");
            stream.flush().await.expect("flush response");
            request
        });
        (format!("http://{address}"), handle)
    }

    async fn read_request(stream: &mut tokio::net::TcpStream) -> CapturedRequest {
        let mut buffer = Vec::new();
        let mut chunk = [0_u8; 4096];
        let header_end;
        loop {
            let read = stream.read(&mut chunk).await.expect("read request");
            assert!(read > 0, "connection closed before headers");
            buffer.extend_from_slice(&chunk[..read]);
            if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                header_end = position + 4;
                break;
            }
        }

        let header_text = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
        let mut lines = header_text.lines();
        let request_line = lines.next().expect("request line");
        let mut parts = request_line.split_whitespace();
        let method = parts.next().expect("method").to_owned();
        let path = parts.next().expect("path").to_owned();

        let mut headers = HashMap::new();
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
            }
        }
        let content_length = headers
            .get("content-length")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);

        while buffer.len() < header_end + content_length {
            let read = stream.read(&mut chunk).await.expect("read body");
            assert!(read > 0, "connection closed before body");
            buffer.extend_from_slice(&chunk[..read]);
        }
        let body =
            String::from_utf8_lossy(&buffer[header_end..header_end + content_length]).into_owned();

        CapturedRequest {
            method,
            path,
            headers,
            body,
        }
    }

    fn sample_page() -> PageContext {
        PageContext {
            url: "https://example.com".to_owned(),
            title: "Example".to_owned(),
            text_excerpt: "Hello from the page.".to_owned(),
        }
    }

    #[test]
    fn openai_url_handles_base_and_versioned_endpoints() {
        assert_eq!(
            openai_chat_url("http://localhost:1234"),
            "http://localhost:1234/v1/chat/completions"
        );
        assert_eq!(
            openai_chat_url("http://localhost:1234/"),
            "http://localhost:1234/v1/chat/completions"
        );
        assert_eq!(
            openai_chat_url("https://api.openai.com/v1"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            openai_chat_url("https://api.openai.com/v1/"),
            "https://api.openai.com/v1/chat/completions"
        );
    }

    #[tokio::test]
    async fn ollama_chat_round_trip() {
        let body = r#"{
            "model": "llama3.2",
            "message": {"role": "assistant", "content": "Hello from Ollama"},
            "prompt_eval_count": 12,
            "eval_count": 5
        }"#
        .to_owned();
        let (endpoint, handle) = spawn_mock_server(MockResponse { status: 200, body }).await;
        let client = AiClient::new(AiProviderConfig::Ollama {
            endpoint,
            model: "llama3.2".to_owned(),
        });

        let messages = vec![ChatMessage::new(ChatRole::User, "Hi")];
        let response = client.chat(&messages).await.expect("ollama round trip");

        assert_eq!(response.content, "Hello from Ollama");
        assert_eq!(response.model, "llama3.2");
        assert_eq!(response.prompt_tokens, Some(12));
        assert_eq!(response.completion_tokens, Some(5));

        let captured = handle.await.expect("mock task");
        assert_eq!(captured.method, "POST");
        assert_eq!(captured.path, "/api/chat");
        let sent: serde_json::Value = serde_json::from_str(&captured.body).expect("request json");
        assert_eq!(sent["model"], "llama3.2");
        assert_eq!(sent["stream"], false);
        assert_eq!(sent["messages"][0]["role"], "user");
        assert_eq!(sent["messages"][0]["content"], "Hi");
    }

    #[tokio::test]
    async fn ollama_summarize_page_round_trip() {
        let body = r#"{
            "message": {"content": "A short summary"}
        }"#
        .to_owned();
        let (endpoint, handle) = spawn_mock_server(MockResponse { status: 200, body }).await;
        let client = AiClient::new(AiProviderConfig::Ollama {
            endpoint,
            model: "fallback-model".to_owned(),
        });

        let response = client
            .summarize_page(&sample_page())
            .await
            .expect("summarize round trip");
        assert_eq!(response.content, "A short summary");
        assert_eq!(response.model, "fallback-model");
        assert_eq!(response.prompt_tokens, None);

        let captured = handle.await.expect("mock task");
        let sent: serde_json::Value = serde_json::from_str(&captured.body).expect("request json");
        assert_eq!(sent["messages"][0]["role"], "system");
        assert!(
            sent["messages"][1]["content"]
                .as_str()
                .expect("user content")
                .contains("Hello from the page.")
        );
    }

    #[tokio::test]
    async fn openai_chat_round_trip_with_bearer_override() {
        let body = r#"{
            "model": "gpt-4o-mini",
            "choices": [{"message": {"role": "assistant", "content": "OpenAI reply"}}],
            "usage": {"prompt_tokens": 20, "completion_tokens": 7}
        }"#
        .to_owned();
        let (endpoint, handle) = spawn_mock_server(MockResponse { status: 200, body }).await;
        let client = AiClient::new(AiProviderConfig::OpenAiCompatible {
            endpoint,
            model: "gpt-4o-mini".to_owned(),
            api_key_env: "RUSTOMIUM_TEST_UNSET_KEY".to_owned(),
        })
        .with_api_key("sk-test-secret".to_owned());

        let response = client
            .extract_key_points(&sample_page())
            .await
            .expect("openai round trip");

        assert_eq!(response.content, "OpenAI reply");
        assert_eq!(response.model, "gpt-4o-mini");
        assert_eq!(response.prompt_tokens, Some(20));
        assert_eq!(response.completion_tokens, Some(7));

        let captured = handle.await.expect("mock task");
        assert_eq!(captured.method, "POST");
        assert_eq!(captured.path, "/v1/chat/completions");
        assert_eq!(
            captured.headers.get("authorization").map(String::as_str),
            Some("Bearer sk-test-secret")
        );
        let sent: serde_json::Value = serde_json::from_str(&captured.body).expect("request json");
        assert_eq!(sent["model"], "gpt-4o-mini");
        assert_eq!(sent["stream"], false);
        assert_eq!(sent["messages"][0]["role"], "system");
    }

    #[tokio::test]
    async fn openai_chat_uses_env_api_key() {
        let variable = "PATH";
        let expected_key = std::env::var(variable).expect("PATH is set in test environment");
        let body = r#"{
            "model": "env-model",
            "choices": [{"message": {"content": "Env key reply"}}]
        }"#
        .to_owned();
        let (endpoint, handle) = spawn_mock_server(MockResponse { status: 200, body }).await;
        let client = AiClient::new(AiProviderConfig::OpenAiCompatible {
            endpoint,
            model: "env-model".to_owned(),
            api_key_env: variable.to_owned(),
        });

        let response = client
            .translate_page(&sample_page(), "French")
            .await
            .expect("env key round trip");

        assert_eq!(response.content, "Env key reply");
        assert_eq!(response.prompt_tokens, None);

        let captured = handle.await.expect("mock task");
        assert_eq!(
            captured.headers.get("authorization"),
            Some(&format!("Bearer {expected_key}"))
        );
        let sent: serde_json::Value = serde_json::from_str(&captured.body).expect("request json");
        assert!(
            sent["messages"][0]["content"]
                .as_str()
                .expect("system content")
                .contains("French")
        );
    }

    #[tokio::test]
    async fn openai_chat_with_versioned_endpoint_appends_chat_completions() {
        let body = r#"{
            "choices": [{"message": {"content": "Versioned"}}]
        }"#
        .to_owned();
        let (endpoint, handle) = spawn_mock_server(MockResponse { status: 200, body }).await;
        let client = AiClient::new(AiProviderConfig::OpenAiCompatible {
            endpoint: format!("{endpoint}/v1"),
            model: "model".to_owned(),
            api_key_env: "UNUSED".to_owned(),
        })
        .with_api_key("key".to_owned());

        let response = client
            .chat(&[ChatMessage::new(ChatRole::User, "ping")])
            .await
            .expect("versioned round trip");
        assert_eq!(response.content, "Versioned");

        let captured = handle.await.expect("mock task");
        assert_eq!(captured.path, "/v1/chat/completions");
    }

    #[tokio::test]
    async fn openai_missing_api_key_fails_before_network() {
        let client = AiClient::new(AiProviderConfig::OpenAiCompatible {
            endpoint: "http://127.0.0.1:1".to_owned(),
            model: "model".to_owned(),
            api_key_env: "RUSTOMIUM_DEFINITELY_UNSET_KEY".to_owned(),
        });

        let error = client
            .chat(&[ChatMessage::new(ChatRole::User, "hello")])
            .await
            .expect_err("missing key must fail");
        assert!(matches!(error, AiError::MissingApiKey));
    }

    #[tokio::test]
    async fn http_error_status_surfaces_provider_error() {
        let (endpoint, handle) = spawn_mock_server(MockResponse {
            status: 500,
            body: r#"{"error":"boom"}"#.to_owned(),
        })
        .await;
        let client = AiClient::new(AiProviderConfig::Ollama {
            endpoint,
            model: "llama3.2".to_owned(),
        });

        let error = client
            .translate_page(&sample_page(), "Spanish")
            .await
            .expect_err("500 must fail");
        match error {
            AiError::ProviderError { status, body } => {
                assert_eq!(status, 500);
                assert_eq!(body, r#"{"error":"boom"}"#);
            }
            other => panic!("unexpected error: {other:?}"),
        }
        let captured = handle.await.expect("mock task");
        assert_eq!(captured.path, "/api/chat");
    }

    #[tokio::test]
    async fn openai_http_error_status_surfaces_provider_error() {
        let (endpoint, handle) = spawn_mock_server(MockResponse {
            status: 429,
            body: "rate limited".to_owned(),
        })
        .await;
        let client = AiClient::new(AiProviderConfig::OpenAiCompatible {
            endpoint,
            model: "gpt-4o-mini".to_owned(),
            api_key_env: "UNUSED".to_owned(),
        })
        .with_api_key("sk-key".to_owned());

        let error = client
            .chat(&[ChatMessage::new(ChatRole::User, "hi")])
            .await
            .expect_err("429 must fail");
        match error {
            AiError::ProviderError { status, body } => {
                assert_eq!(status, 429);
                assert_eq!(body, "rate limited");
            }
            other => panic!("unexpected error: {other:?}"),
        }
        let _ = handle.await.expect("mock task");
    }

    #[tokio::test]
    async fn invalid_provider_response_is_reported() {
        let (endpoint, handle) = spawn_mock_server(MockResponse {
            status: 200,
            body: "not json".to_owned(),
        })
        .await;
        let client = AiClient::new(AiProviderConfig::Ollama {
            endpoint,
            model: "llama3.2".to_owned(),
        });

        let error = client
            .chat(&[ChatMessage::new(ChatRole::User, "hi")])
            .await
            .expect_err("invalid json must fail");
        assert!(matches!(error, AiError::InvalidResponse(_)));
        let _ = handle.await.expect("mock task");
    }

    #[tokio::test]
    async fn empty_prompt_is_rejected_without_request() {
        let client = AiClient::new(AiProviderConfig::Ollama {
            endpoint: "http://127.0.0.1:1".to_owned(),
            model: "llama3.2".to_owned(),
        });

        assert!(matches!(client.chat(&[]).await, Err(AiError::EmptyPrompt)));
        assert!(matches!(
            client
                .chat(&[ChatMessage::new(ChatRole::User, "   ")])
                .await,
            Err(AiError::EmptyPrompt)
        ));
        assert!(matches!(
            client.chat_with_page(None, &[], "  ").await,
            Err(AiError::EmptyPrompt)
        ));
        assert!(matches!(
            client.translate_page(&sample_page(), "  ").await,
            Err(AiError::EmptyPrompt)
        ));
    }

    #[tokio::test]
    async fn chat_with_page_sends_history_and_question() {
        let body = r#"{
            "message": {"content": "Follow-up answer"}
        }"#
        .to_owned();
        let (endpoint, handle) = spawn_mock_server(MockResponse { status: 200, body }).await;
        let client = AiClient::new(AiProviderConfig::Ollama {
            endpoint,
            model: "llama3.2".to_owned(),
        });
        let history = [
            ChatMessage::new(ChatRole::User, "First question"),
            ChatMessage::new(ChatRole::Assistant, "First answer"),
        ];

        let response = client
            .chat_with_page(Some(&sample_page()), &history, "Second question")
            .await
            .expect("chat with page round trip");
        assert_eq!(response.content, "Follow-up answer");

        let captured = handle.await.expect("mock task");
        let sent: serde_json::Value = serde_json::from_str(&captured.body).expect("request json");
        let messages = sent["messages"].as_array().expect("messages array");
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0]["role"], "system");
        assert_eq!(messages[1]["content"], "First question");
        assert_eq!(messages[2]["role"], "assistant");
        assert_eq!(messages[2]["content"], "First answer");
        assert_eq!(messages[3]["role"], "user");
        assert_eq!(messages[3]["content"], "Second question");
    }
}
