//! Typed CDP domain payloads and the [`CdpBackend`] integration trait.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Browser metadata returned by `Browser.getVersion`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserVersion {
    /// CDP protocol version.
    pub protocol_version: String,
    /// Product name and version.
    pub product: String,
    /// Source revision identifier.
    pub revision: String,
    /// User-Agent string used by the browser.
    pub user_agent: String,
    /// JavaScript engine version.
    pub js_version: String,
}

impl Default for BrowserVersion {
    fn default() -> Self {
        Self {
            protocol_version: "1.3".to_owned(),
            product: "Rustomium/0.1.0".to_owned(),
            revision: "1".to_owned(),
            user_agent: "Rustomium/0.1.0".to_owned(),
            js_version: "12.0".to_owned(),
        }
    }
}

/// Description of a debuggable target returned by `Target.getTargets`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    /// Unique target identifier.
    pub target_id: String,
    /// Target kind, for example `page`.
    #[serde(rename = "type")]
    pub target_type: String,
    /// Target title.
    pub title: String,
    /// Current target URL.
    pub url: String,
    /// Whether a debugger is attached to the target.
    pub attached: bool,
}

impl Default for TargetInfo {
    fn default() -> Self {
        Self {
            target_id: "tab-1".to_owned(),
            target_type: "page".to_owned(),
            title: "New Tab".to_owned(),
            url: "about:blank".to_owned(),
            attached: true,
        }
    }
}

/// Parameters for `Page.navigate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavigateParams {
    /// Destination URL.
    pub url: String,
}

/// Result returned by `Page.navigate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigateResult {
    /// Frame identifier that initiated the navigation.
    pub frame_id: String,
    /// Loader identifier for the new document, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loader_id: Option<String>,
    /// Error text reported by the navigation engine, when it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_text: Option<String>,
}

impl Default for NavigateResult {
    fn default() -> Self {
        Self {
            frame_id: "frame-1".to_owned(),
            loader_id: Some("loader-1".to_owned()),
            error_text: None,
        }
    }
}

/// Parameters for `Runtime.evaluate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluateParams {
    /// JavaScript expression to evaluate.
    pub expression: String,
}

/// Result returned by `Runtime.evaluate`.
///
/// The [`result`](Self::result) value holds the CDP remote object produced by
/// evaluation, so the JSON-RPC response body matches `{"result": {...}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvaluateResult {
    /// Remote-object description of the evaluated value.
    pub result: Value,
}

impl EvaluateResult {
    /// Wraps a remote-object value as an evaluation result.
    #[must_use]
    pub fn new(result: Value) -> Self {
        Self { result }
    }

    /// Builds a remote-object result for a string value.
    #[must_use]
    pub fn string(value: impl Into<String>) -> Self {
        Self::new(json!({
            "type": "string",
            "value": value.into(),
        }))
    }
}

/// Summary of a DOM node returned by `DOM.getDocument`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomNodeSummary {
    /// Node identifier unique within the document.
    pub node_id: u64,
    /// CDP node type (`9` is a document node).
    pub node_type: u32,
    /// Node name, for example `#document`.
    pub node_name: String,
    /// Local element name, when applicable.
    pub local_name: String,
    /// Node value for text and attribute nodes.
    pub node_value: String,
    /// Number of direct children.
    pub child_node_count: u32,
}

/// Browser/tab state that the dispatcher delegates to.
pub trait CdpBackend {
    /// Returns browser version metadata.
    fn browser_version(&self) -> BrowserVersion;

    /// Lists the debuggable targets currently known to the browser.
    fn list_targets(&self) -> Vec<TargetInfo>;

    /// Navigates a tab to `url`.
    ///
    /// # Errors
    ///
    /// Returns a backend-specific error message when navigation cannot start.
    fn navigate(&mut self, url: &str) -> Result<NavigateResult, String>;

    /// Evaluates a JavaScript `expression` in the active page context.
    ///
    /// # Errors
    ///
    /// Returns a backend-specific error message when evaluation fails.
    fn evaluate_js(&mut self, expression: &str) -> Result<EvaluateResult, String>;

    /// Returns a summary of the current document root.
    ///
    /// # Errors
    ///
    /// Returns a backend-specific error message when no document is available.
    fn get_document(&self) -> Result<DomNodeSummary, String>;
}

/// Deterministic in-memory backend for tests and headless demos.
#[derive(Debug, Clone)]
pub struct MockCdpBackend {
    version: BrowserVersion,
    targets: Vec<TargetInfo>,
    document: DomNodeSummary,
    navigated_urls: Vec<String>,
    evaluated_expressions: Vec<String>,
}

impl Default for MockCdpBackend {
    fn default() -> Self {
        Self {
            version: BrowserVersion::default(),
            targets: vec![TargetInfo::default()],
            document: DomNodeSummary {
                node_id: 1,
                node_type: 9,
                node_name: "#document".to_owned(),
                local_name: String::new(),
                node_value: String::new(),
                child_node_count: 1,
            },
            navigated_urls: Vec::new(),
            evaluated_expressions: Vec::new(),
        }
    }
}

impl MockCdpBackend {
    /// Creates a mock backend populated with default values.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the browser version returned by the mock.
    #[must_use]
    pub fn with_version(mut self, version: BrowserVersion) -> Self {
        self.version = version;
        self
    }

    /// Replaces the target list returned by the mock.
    #[must_use]
    pub fn with_targets(mut self, targets: Vec<TargetInfo>) -> Self {
        self.targets = targets;
        self
    }

    /// Replaces the document summary returned by the mock.
    #[must_use]
    pub fn with_document(mut self, document: DomNodeSummary) -> Self {
        self.document = document;
        self
    }

    /// URLs passed to [`CdpBackend::navigate`], in call order.
    #[must_use]
    pub fn navigated_urls(&self) -> &[String] {
        &self.navigated_urls
    }

    /// Expressions passed to [`CdpBackend::evaluate_js`], in call order.
    #[must_use]
    pub fn evaluated_expressions(&self) -> &[String] {
        &self.evaluated_expressions
    }
}

impl CdpBackend for MockCdpBackend {
    fn browser_version(&self) -> BrowserVersion {
        self.version.clone()
    }

    fn list_targets(&self) -> Vec<TargetInfo> {
        self.targets.clone()
    }

    fn navigate(&mut self, url: &str) -> Result<NavigateResult, String> {
        self.navigated_urls.push(url.to_owned());
        Ok(NavigateResult::default())
    }

    fn evaluate_js(&mut self, expression: &str) -> Result<EvaluateResult, String> {
        self.evaluated_expressions.push(expression.to_owned());
        Ok(EvaluateResult::string(expression))
    }

    fn get_document(&self) -> Result<DomNodeSummary, String> {
        Ok(self.document.clone())
    }
}
