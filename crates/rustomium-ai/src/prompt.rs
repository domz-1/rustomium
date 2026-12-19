//! Chat message types, page context, and prompt builders for the AI sidebar.

use serde::{Deserialize, Serialize};

/// Role of a message in a chat conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    /// Instructions that define the assistant's behavior.
    System,
    /// Input authored by the user.
    User,
    /// A previous reply from the assistant.
    Assistant,
}

/// A single message in a chat conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Who authored the message.
    pub role: ChatRole,
    /// Text content of the message.
    pub content: String,
}

impl ChatMessage {
    /// Creates a new chat message from a role and content.
    #[must_use]
    pub fn new(role: ChatRole, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
        }
    }
}

/// Context extracted from the page currently open in the active tab.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PageContext {
    /// Page URL.
    pub url: String,
    /// Page title.
    pub title: String,
    /// Visible page text excerpt.
    pub text_excerpt: String,
}

/// Truncates text to at most `max_chars` Unicode scalar values, adding an ellipsis when cut.
///
/// Truncation never splits a UTF-8 code point, so Arabic text and emoji remain valid. Trailing
/// whitespace before the ellipsis is removed so the result ends cleanly.
#[must_use]
pub fn truncate_context(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }

    let keep = max_chars - 1;
    let mut truncated: String = text.chars().take(keep).collect();
    let trimmed_len = truncated.trim_end().len();
    truncated.truncate(trimmed_len);
    truncated.push('…');
    truncated
}

fn format_page_context(page: &PageContext, max_chars: usize) -> String {
    let excerpt = truncate_context(&page.text_excerpt, max_chars);
    format!(
        "Title: {}\nURL: {}\nExcerpt:\n{}",
        page.title, page.url, excerpt
    )
}

/// Builds the messages for summarizing the current page.
#[must_use]
pub fn build_summarize_messages(page: &PageContext, max_chars: usize) -> Vec<ChatMessage> {
    let context = format_page_context(page, max_chars);
    vec![
        ChatMessage::new(
            ChatRole::System,
            "You summarize web pages clearly and concisely. Use only the provided page context.",
        ),
        ChatMessage::new(
            ChatRole::User,
            format!("Summarize the following web page:\n\n{context}"),
        ),
    ]
}

/// Builds the messages for extracting key points from the current page.
#[must_use]
pub fn build_key_points_messages(page: &PageContext, max_chars: usize) -> Vec<ChatMessage> {
    let context = format_page_context(page, max_chars);
    vec![
        ChatMessage::new(
            ChatRole::System,
            "You extract the most important points from web pages as a concise bulleted list.",
        ),
        ChatMessage::new(
            ChatRole::User,
            format!("List the key points from the following web page:\n\n{context}"),
        ),
    ]
}

/// Builds the messages for translating the current page into `target_lang`.
#[must_use]
pub fn build_translate_messages(
    page: &PageContext,
    target_lang: &str,
    max_chars: usize,
) -> Vec<ChatMessage> {
    let context = format_page_context(page, max_chars);
    vec![
        ChatMessage::new(
            ChatRole::System,
            format!(
                "You translate web page content into {target_lang}. Preserve meaning, formatting, \
                 and structure. Return only the translation."
            ),
        ),
        ChatMessage::new(
            ChatRole::User,
            format!("Translate the following web page into {target_lang}:\n\n{context}"),
        ),
    ]
}

/// Builds the messages for a chat turn, optionally grounded in the current page context.
#[must_use]
pub fn build_chat_messages(
    page: Option<&PageContext>,
    history: &[ChatMessage],
    user_question: &str,
    max_chars: usize,
) -> Vec<ChatMessage> {
    let system = page.map_or_else(
        || "You are a helpful assistant embedded in a web browser sidebar.".to_owned(),
        |page| {
            format!(
                "You are a helpful assistant embedded in a web browser sidebar. Answer using the \
                 provided page context when relevant.\n\n{}",
                format_page_context(page, max_chars)
            )
        },
    );

    let mut messages = Vec::with_capacity(history.len() + 2);
    messages.push(ChatMessage::new(ChatRole::System, system));
    messages.extend(history.iter().cloned());
    messages.push(ChatMessage::new(ChatRole::User, user_question));
    messages
}

#[cfg(test)]
mod tests {
    use super::{
        ChatMessage, ChatRole, PageContext, build_chat_messages, build_key_points_messages,
        build_summarize_messages, build_translate_messages, truncate_context,
    };

    fn sample_page() -> PageContext {
        PageContext {
            url: "https://example.com/article".to_owned(),
            title: "Example Article".to_owned(),
            text_excerpt: "Rust makes systems programming safe and fast.".to_owned(),
        }
    }

    #[test]
    fn truncate_context_returns_short_text_unchanged() {
        assert_eq!(truncate_context("hello", 5), "hello");
        assert_eq!(truncate_context("hello", 10), "hello");
        assert_eq!(truncate_context("", 0), "");
    }

    #[test]
    fn truncate_context_handles_zero_and_one_budget() {
        assert_eq!(truncate_context("hello", 0), "");
        assert_eq!(truncate_context("hello", 1), "…");
        assert_eq!(truncate_context("a", 1), "a");
    }

    #[test]
    fn truncate_context_is_utf8_safe_for_arabic_and_emoji() {
        let arabic = "مرحبا بالعالم هذا نص عربي طويل للاختبار";
        let truncated_arabic = truncate_context(arabic, 10);
        assert_eq!(truncated_arabic.chars().count(), 10);
        assert!(truncated_arabic.ends_with('…'));
        assert!(arabic.starts_with(&truncated_arabic[..truncated_arabic.len() - '…'.len_utf8()]));

        let emoji = "🦀🚀✨🌍🔥💡🧪📚🎯🛡️";
        let truncated_emoji = truncate_context(emoji, 6);
        assert_eq!(truncated_emoji.chars().count(), 6);
        assert!(truncated_emoji.ends_with('…'));
        assert!(std::str::from_utf8(truncated_emoji.as_bytes()).is_ok());
    }

    #[test]
    fn truncate_context_trims_whitespace_before_ellipsis() {
        assert_eq!(truncate_context("hello world", 7), "hello…");
    }

    #[test]
    fn summarize_prompt_includes_page_context_and_truncates() {
        let mut page = sample_page();
        page.text_excerpt = "abcdefghijklmnopqrstuvwxyz".to_owned();
        let messages = build_summarize_messages(&page, 10);

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, ChatRole::System);
        assert_eq!(messages[1].role, ChatRole::User);
        assert!(messages[1].content.contains("Example Article"));
        assert!(messages[1].content.contains("https://example.com/article"));
        assert!(messages[1].content.contains("abcdefghi…"));
        assert!(!messages[1].content.contains("abcdefghij"));
    }

    #[test]
    fn key_points_prompt_requests_bulleted_points() {
        let page = sample_page();
        let messages = build_key_points_messages(&page, 200);

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, ChatRole::System);
        assert!(messages[0].content.contains("bulleted list"));
        assert!(
            messages[1]
                .content
                .contains("Rust makes systems programming safe and fast.")
        );
    }

    #[test]
    fn translate_prompt_names_target_language() {
        let page = sample_page();
        let messages = build_translate_messages(&page, "Arabic", 200);

        assert_eq!(messages.len(), 2);
        assert!(messages[0].content.contains("Arabic"));
        assert!(messages[1].content.contains("Arabic"));
        assert!(messages[1].content.contains("Example Article"));
    }

    #[test]
    fn chat_prompt_includes_history_and_question() {
        let page = sample_page();
        let history = [
            ChatMessage::new(ChatRole::User, "What is this page about?"),
            ChatMessage::new(ChatRole::Assistant, "It is about Rust."),
        ];
        let messages = build_chat_messages(Some(&page), &history, "Tell me more", 200);

        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0].role, ChatRole::System);
        assert!(messages[0].content.contains("Example Article"));
        assert_eq!(messages[1], history[0]);
        assert_eq!(messages[2], history[1]);
        assert_eq!(messages[3].role, ChatRole::User);
        assert_eq!(messages[3].content, "Tell me more");
    }

    #[test]
    fn chat_prompt_without_page_skips_page_context() {
        let messages = build_chat_messages(None, &[], "Hello", 200);

        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, ChatRole::System);
        assert!(!messages[0].content.contains("Title:"));
        assert_eq!(messages[1].content, "Hello");
    }

    #[test]
    fn chat_roles_serialize_lowercase() {
        let json = serde_json::to_string(&ChatMessage::new(ChatRole::User, "hi"))
            .expect("message serializes");
        assert_eq!(json, r#"{"role":"user","content":"hi"}"#);
    }
}
