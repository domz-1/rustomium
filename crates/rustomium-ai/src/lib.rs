//! Built-in AI sidebar backend for Rustomium.
//!
//! This crate provides prompt construction, safe page-context truncation, and an async HTTP
//! client for local Ollama instances and `OpenAI`-compatible chat completion APIs.

#![forbid(unsafe_code)]

pub mod client;
pub mod error;
pub mod prompt;

pub use client::{AiClient, AiResponse};
pub use error::AiError;
pub use prompt::{
    ChatMessage, ChatRole, PageContext, build_chat_messages, build_key_points_messages,
    build_summarize_messages, build_translate_messages, truncate_context,
};
