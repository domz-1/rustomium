//! Deterministic CDP request dispatcher with enabled-domain tracking and events.

use std::collections::HashSet;
use std::mem;

use serde::Serialize;
use serde_json::{Value, json};

use crate::domains::{CdpBackend, DomNodeSummary, EvaluateParams, NavigateParams, NavigateResult};
use crate::protocol::{
    CdpEvent, CdpRequest, CdpResponse, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST,
    METHOD_NOT_FOUND, PARSE_ERROR,
};

/// CDP domains whose enabled state is tracked by the dispatcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CdpDomain {
    /// Network inspection domain.
    Network,
    /// Page lifecycle domain.
    Page,
    /// JavaScript runtime domain.
    Runtime,
    /// Document object model domain.
    Dom,
}

/// Dispatches CDP JSON-RPC requests to a [`CdpBackend`].
#[derive(Debug, Clone)]
pub struct CdpDispatcher<B: CdpBackend> {
    backend: B,
    enabled_domains: HashSet<CdpDomain>,
    events: Vec<CdpEvent>,
}

impl<B: CdpBackend> CdpDispatcher<B> {
    /// Creates a dispatcher around `backend` with no enabled domains.
    #[must_use]
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            enabled_domains: HashSet::new(),
            events: Vec::new(),
        }
    }

    /// Returns a shared reference to the backend.
    #[must_use]
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Returns a mutable reference to the backend.
    #[must_use]
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// Consumes the dispatcher and returns the underlying backend.
    #[must_use]
    pub fn into_backend(self) -> B {
        self.backend
    }

    /// Returns whether `domain` is currently enabled.
    #[must_use]
    pub fn is_domain_enabled(&self, domain: CdpDomain) -> bool {
        self.enabled_domains.contains(&domain)
    }

    /// Appends an event to the outbound queue.
    fn queue_event(&mut self, event: CdpEvent) {
        self.events.push(event);
    }

    /// Returns queued events without removing them.
    #[must_use]
    pub fn queued_events(&self) -> &[CdpEvent] {
        &self.events
    }

    /// Takes all queued events, leaving the queue empty.
    pub fn drain_events(&mut self) -> Vec<CdpEvent> {
        mem::take(&mut self.events)
    }

    /// Parses a raw JSON-RPC request, dispatches it, and serializes the response.
    ///
    /// Malformed JSON yields [`PARSE_ERROR`]; valid JSON that does not match
    /// [`CdpRequest`] yields [`INVALID_REQUEST`].
    #[must_use]
    pub fn handle_json(&mut self, raw_json: &str) -> String {
        let response = match serde_json::from_str::<Value>(raw_json) {
            Ok(value) => {
                let id = value.get("id").and_then(Value::as_u64).unwrap_or(0);
                match serde_json::from_value::<CdpRequest>(value) {
                    Ok(request) => self.handle_request(request),
                    Err(err) => {
                        CdpResponse::err(id, INVALID_REQUEST, format!("Invalid request: {err}"))
                    }
                }
            }
            Err(err) => CdpResponse::err(0, PARSE_ERROR, format!("Parse error: {err}")),
        };

        serde_json::to_string(&response).unwrap_or_else(|_| {
            r#"{"id":0,"error":{"code":-32603,"message":"Internal error: failed to serialize response"}}"#
                .to_owned()
        })
    }

    /// Dispatches a parsed request and returns its response.
    #[must_use]
    pub fn handle_request(&mut self, req: CdpRequest) -> CdpResponse {
        let CdpRequest { id, method, params } = req;
        match method.as_str() {
            "Browser.getVersion" => self.get_version(id, &params),
            "Target.getTargets" => self.get_targets(id, &params),
            "Page.enable" => self.enable_no_params(id, &params, CdpDomain::Page),
            "Page.navigate" => self.navigate(id, &params),
            "Runtime.enable" => self.enable_no_params(id, &params, CdpDomain::Runtime),
            "Runtime.evaluate" => self.evaluate(id, &params),
            "DOM.enable" => self.enable_no_params(id, &params, CdpDomain::Dom),
            "DOM.getDocument" => self.get_document(id, &params),
            "Network.enable" => self.enable_no_params(id, &params, CdpDomain::Network),
            "Network.disable" => self.disable_no_params(id, &params, CdpDomain::Network),
            _ => CdpResponse::err(id, METHOD_NOT_FOUND, format!("Method not found: {method}")),
        }
    }

    fn get_version(&self, id: u64, params: &Value) -> CdpResponse {
        if let Err(response) = validate_empty_params(id, params) {
            return response;
        }
        Self::serialize_result(id, &self.backend.browser_version())
    }

    fn get_targets(&self, id: u64, params: &Value) -> CdpResponse {
        if let Err(response) = validate_empty_params(id, params) {
            return response;
        }
        let targets = self.backend.list_targets();
        Self::serialize_result(id, &json!({ "targetInfos": targets }))
    }

    fn enable_no_params(&mut self, id: u64, params: &Value, domain: CdpDomain) -> CdpResponse {
        if let Err(response) = validate_empty_params(id, params) {
            return response;
        }
        self.enabled_domains.insert(domain);
        CdpResponse::ok(id, json!({}))
    }

    fn disable_no_params(&mut self, id: u64, params: &Value, domain: CdpDomain) -> CdpResponse {
        if let Err(response) = validate_empty_params(id, params) {
            return response;
        }
        self.enabled_domains.remove(&domain);
        CdpResponse::ok(id, json!({}))
    }

    fn navigate(&mut self, id: u64, params: &Value) -> CdpResponse {
        let navigated: NavigateParams = match parse_params(id, params) {
            Ok(params) => params,
            Err(response) => return response,
        };

        match self.backend.navigate(&navigated.url) {
            Ok(result) => {
                if self.is_domain_enabled(CdpDomain::Page) {
                    self.queue_event(frame_navigated_event(&navigated.url, &result));
                }
                Self::serialize_result(id, &result)
            }
            Err(message) => {
                CdpResponse::err(id, INTERNAL_ERROR, format!("Internal error: {message}"))
            }
        }
    }

    fn evaluate(&mut self, id: u64, params: &Value) -> CdpResponse {
        let evaluated: EvaluateParams = match parse_params(id, params) {
            Ok(params) => params,
            Err(response) => return response,
        };

        match self.backend.evaluate_js(&evaluated.expression) {
            Ok(result) => Self::serialize_result(id, &result),
            Err(message) => {
                CdpResponse::err(id, INTERNAL_ERROR, format!("Internal error: {message}"))
            }
        }
    }

    fn get_document(&self, id: u64, params: &Value) -> CdpResponse {
        if let Err(response) = validate_empty_params(id, params) {
            return response;
        }
        match self.backend.get_document() {
            Ok(root) => Self::serialize_document(id, root),
            Err(message) => {
                CdpResponse::err(id, INTERNAL_ERROR, format!("Internal error: {message}"))
            }
        }
    }

    fn serialize_document(id: u64, root: DomNodeSummary) -> CdpResponse {
        match serde_json::to_value(root) {
            Ok(root) => CdpResponse::ok(id, json!({ "root": root })),
            Err(err) => CdpResponse::err(id, INTERNAL_ERROR, format!("Internal error: {err}")),
        }
    }

    fn serialize_result<T: Serialize>(id: u64, value: &T) -> CdpResponse {
        match serde_json::to_value(value) {
            Ok(result) => CdpResponse::ok(id, result),
            Err(err) => CdpResponse::err(id, INTERNAL_ERROR, format!("Internal error: {err}")),
        }
    }
}

fn validate_empty_params(id: u64, params: &Value) -> Result<(), CdpResponse> {
    match params {
        Value::Null | Value::Object(_) => Ok(()),
        _ => Err(CdpResponse::err(
            id,
            INVALID_PARAMS,
            "Invalid params: expected an object",
        )),
    }
}

fn parse_params<T: serde::de::DeserializeOwned>(id: u64, params: &Value) -> Result<T, CdpResponse> {
    serde_json::from_value(params.clone())
        .map_err(|err| CdpResponse::err(id, INVALID_PARAMS, format!("Invalid params: {err}")))
}

fn frame_navigated_event(url: &str, result: &NavigateResult) -> CdpEvent {
    let mut frame = serde_json::Map::new();
    frame.insert("id".to_owned(), Value::String(result.frame_id.clone()));
    frame.insert("url".to_owned(), Value::String(url.to_owned()));
    frame.insert("mimeType".to_owned(), Value::String("text/html".to_owned()));
    if let Some(loader_id) = &result.loader_id {
        frame.insert("loaderId".to_owned(), Value::String(loader_id.clone()));
    }

    CdpEvent::new(
        "Page.frameNavigated",
        json!({ "frame": Value::Object(frame) }),
    )
}
