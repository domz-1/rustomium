//! Browser settings shared by profiles and the UI.

use serde::{Deserialize, Serialize};

use crate::omnibox::SearchEngine;

/// Orientation of the tab strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TabLayout {
    /// Chrome-style tabs across the top.
    #[default]
    Horizontal,
    /// Arc/Zen-style tabs down the side.
    Vertical,
}

/// Color theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    /// Always use the dark theme.
    Dark,
    /// Always use the light theme.
    Light,
    /// Follow the operating system preference.
    #[default]
    System,
}

/// Configuration for the built-in AI sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "snake_case")]
pub enum AiProviderConfig {
    /// A locally running Ollama instance.
    Ollama {
        /// Base endpoint, for example `http://127.0.0.1:11434`.
        endpoint: String,
        /// Model name, for example `llama3.2`.
        model: String,
    },
    /// Any API compatible with the `OpenAI` chat completions format.
    OpenAiCompatible {
        /// Base endpoint, for example `https://api.openai.com/v1`.
        endpoint: String,
        /// Model name, for example `gpt-4o-mini`.
        model: String,
        /// Environment variable that holds the API key.
        api_key_env: String,
    },
}

impl Default for AiProviderConfig {
    fn default() -> Self {
        Self::Ollama {
            endpoint: "http://127.0.0.1:11434".to_owned(),
            model: "llama3.2".to_owned(),
        }
    }
}

/// User-configurable browser settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    /// Page opened for new tabs and the Home button.
    pub home_url: String,
    /// Engine used when Omnibox input is a search query.
    pub search_engine: SearchEngine,
    /// Tab strip orientation.
    pub tab_layout: TabLayout,
    /// Color theme preference.
    pub theme: ThemeMode,
    /// Whether the ad/tracker shield is enabled.
    pub shield_enabled: bool,
    /// Whether `http://` navigations are upgraded to `https://`.
    pub https_only: bool,
    /// Minutes of inactivity before a tab is suspended; `0` disables suspension.
    pub auto_suspend_minutes: u64,
    /// AI sidebar provider configuration.
    pub ai: AiProviderConfig,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            home_url: "rustomium://newtab".to_owned(),
            search_engine: SearchEngine::default(),
            tab_layout: TabLayout::default(),
            theme: ThemeMode::default(),
            shield_enabled: true,
            https_only: true,
            auto_suspend_minutes: 15,
            ai: AiProviderConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AiProviderConfig, BrowserSettings, TabLayout, ThemeMode};
    use crate::omnibox::SearchEngine;

    #[test]
    fn defaults_are_sensible() {
        let settings = BrowserSettings::default();
        assert_eq!(settings.home_url, "rustomium://newtab");
        assert_eq!(settings.search_engine, SearchEngine::Google);
        assert_eq!(settings.tab_layout, TabLayout::Horizontal);
        assert_eq!(settings.theme, ThemeMode::System);
        assert!(settings.shield_enabled);
        assert!(settings.https_only);
        assert_eq!(settings.auto_suspend_minutes, 15);
        assert_eq!(
            settings.ai,
            AiProviderConfig::Ollama {
                endpoint: "http://127.0.0.1:11434".to_owned(),
                model: "llama3.2".to_owned(),
            }
        );
    }

    #[test]
    fn settings_round_trip_through_json() {
        let settings = BrowserSettings {
            home_url: "https://example.com".to_owned(),
            search_engine: SearchEngine::Kagi,
            tab_layout: TabLayout::Vertical,
            theme: ThemeMode::Dark,
            shield_enabled: false,
            https_only: false,
            auto_suspend_minutes: 30,
            ai: AiProviderConfig::OpenAiCompatible {
                endpoint: "https://api.openai.com/v1".to_owned(),
                model: "gpt-4o-mini".to_owned(),
                api_key_env: "OPENAI_API_KEY".to_owned(),
            },
        };

        let json = serde_json::to_string(&settings).expect("settings serialize");
        let decoded: BrowserSettings = serde_json::from_str(&json).expect("settings deserialize");
        assert_eq!(decoded, settings);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let settings: BrowserSettings = serde_json::from_str(
            r#"{"theme":"dark","tab_layout":"vertical","auto_suspend_minutes":30}"#,
        )
        .expect("partial settings deserialize");

        assert_eq!(settings.theme, ThemeMode::Dark);
        assert_eq!(settings.tab_layout, TabLayout::Vertical);
        assert_eq!(settings.auto_suspend_minutes, 30);
        assert_eq!(settings.home_url, BrowserSettings::default().home_url);
        assert!(settings.shield_enabled);
    }

    #[test]
    fn custom_search_engine_round_trips() {
        let settings = BrowserSettings {
            search_engine: SearchEngine::Custom {
                name: "Brave".to_owned(),
                query_template: "https://search.brave.com/search?q={query}".to_owned(),
            },
            ..BrowserSettings::default()
        };

        let json = serde_json::to_string(&settings).expect("settings serialize");
        let decoded: BrowserSettings = serde_json::from_str(&json).expect("settings deserialize");
        assert_eq!(decoded.search_engine, settings.search_engine);
    }

    #[test]
    fn ai_provider_variants_round_trip() {
        let providers = [
            AiProviderConfig::Ollama {
                endpoint: "http://localhost:11434".to_owned(),
                model: "mistral".to_owned(),
            },
            AiProviderConfig::OpenAiCompatible {
                endpoint: "https://api.example.com/v1".to_owned(),
                model: "example-model".to_owned(),
                api_key_env: "EXAMPLE_API_KEY".to_owned(),
            },
        ];

        for provider in providers {
            let json = serde_json::to_string(&provider).expect("provider serializes");
            let decoded: AiProviderConfig =
                serde_json::from_str(&json).expect("provider deserializes");
            assert_eq!(decoded, provider);
        }
    }

    #[test]
    fn enums_serialize_as_snake_case_strings() {
        assert_eq!(
            serde_json::to_string(&TabLayout::Horizontal).expect("layout serializes"),
            "\"horizontal\""
        );
        assert_eq!(
            serde_json::to_string(&ThemeMode::System).expect("theme serializes"),
            "\"system\""
        );
        assert_eq!(
            serde_json::to_string(&SearchEngine::DuckDuckGo).expect("engine serializes"),
            "{\"kind\":\"duckduckgo\"}"
        );
    }
}
