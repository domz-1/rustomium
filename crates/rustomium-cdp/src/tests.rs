use serde_json::{Value, json};

use crate::{
    BrowserVersion, CdpBackend, CdpDispatcher, CdpDomain, CdpEvent, CdpRequest, CdpResponse,
    DomNodeSummary, EvaluateResult, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST,
    METHOD_NOT_FOUND, MockCdpBackend, NavigateResult, PARSE_ERROR, TargetInfo,
};

struct FailingBackend;

impl CdpBackend for FailingBackend {
    fn browser_version(&self) -> BrowserVersion {
        BrowserVersion::default()
    }

    fn list_targets(&self) -> Vec<TargetInfo> {
        Vec::new()
    }

    fn navigate(&mut self, _url: &str) -> Result<NavigateResult, String> {
        Err("navigation failed".to_owned())
    }

    fn evaluate_js(&mut self, _expression: &str) -> Result<EvaluateResult, String> {
        Err("evaluation failed".to_owned())
    }

    fn get_document(&self) -> Result<DomNodeSummary, String> {
        Err("no document".to_owned())
    }
}

fn request(id: u64, method: &str, params: Value) -> CdpRequest {
    CdpRequest {
        id,
        method: method.to_owned(),
        params,
    }
}

fn parse_response(raw: &str) -> CdpResponse {
    serde_json::from_str(raw).expect("valid response JSON")
}

#[test]
fn request_params_default_to_empty_object() {
    let req: CdpRequest = serde_json::from_str(r#"{"id":7,"method":"Page.enable"}"#)
        .expect("request parses without params");
    assert_eq!(req.id, 7);
    assert_eq!(req.method, "Page.enable");
    assert_eq!(req.params, json!({}));
}

#[test]
fn response_constructors_produce_expected_shapes() {
    let ok = CdpResponse::ok(1, json!({"value": 42}));
    assert_eq!(ok.result, Some(json!({"value": 42})));
    assert!(ok.error.is_none());

    let err = CdpResponse::err(2, INVALID_PARAMS, "bad params");
    assert!(err.result.is_none());
    let error = err.error.as_ref().expect("error object present");
    assert_eq!(error.code, INVALID_PARAMS);
    assert_eq!(error.message, "bad params");
    assert!(error.data.is_none());

    let serialized = serde_json::to_value(&err).expect("response serializes");
    assert!(serialized.get("result").is_none());
    assert_eq!(serialized["id"], 2);
}

#[test]
fn malformed_json_returns_parse_error() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    let response = parse_response(&dispatcher.handle_json("{not json"));
    assert_eq!(response.id, 0);
    assert!(response.result.is_none());
    let error = response.error.expect("error present");
    assert_eq!(error.code, PARSE_ERROR);
    assert!(error.message.contains("Parse error"));
}

#[test]
fn structurally_invalid_request_returns_invalid_request() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());

    let missing_method = parse_response(&dispatcher.handle_json(r#"{"id":9}"#));
    assert_eq!(missing_method.id, 9);
    assert_eq!(
        missing_method.error.expect("error present").code,
        INVALID_REQUEST
    );

    let wrong_type = parse_response(&dispatcher.handle_json(r#"{"id":10,"method":5}"#));
    assert_eq!(wrong_type.id, 10);
    assert_eq!(
        wrong_type.error.expect("error present").code,
        INVALID_REQUEST
    );

    let not_object = parse_response(&dispatcher.handle_json("[1,2,3]"));
    assert_eq!(
        not_object.error.expect("error present").code,
        INVALID_REQUEST
    );
}

#[test]
fn browser_get_version_returns_backend_metadata() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    let response = dispatcher.handle_request(request(1, "Browser.getVersion", json!({})));
    assert!(response.error.is_none());
    let result = response.result.expect("result present");
    assert_eq!(result["product"], "Rustomium/0.1.0");
    assert_eq!(result["protocolVersion"], "1.3");
    assert_eq!(result["userAgent"], "Rustomium/0.1.0");
    assert!(result.get("protocol_version").is_none());
}

#[test]
fn target_get_targets_returns_target_infos() {
    let target = TargetInfo {
        target_id: "tab-9".to_owned(),
        target_type: "page".to_owned(),
        title: "Example".to_owned(),
        url: "https://example.com/".to_owned(),
        attached: false,
    };
    let backend = MockCdpBackend::new().with_targets(vec![target]);
    let mut dispatcher = CdpDispatcher::new(backend);

    let response = dispatcher.handle_request(request(2, "Target.getTargets", json!({})));
    assert!(response.error.is_none());
    let result = response.result.expect("result present");
    let infos = result["targetInfos"].as_array().expect("targetInfos array");
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0]["targetId"], "tab-9");
    assert_eq!(infos[0]["type"], "page");
    assert_eq!(infos[0]["url"], "https://example.com/");
}

#[test]
fn page_enable_then_navigate_emits_frame_navigated_event() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    let enabled = dispatcher.handle_request(request(1, "Page.enable", json!({})));
    assert!(enabled.error.is_none());
    assert!(dispatcher.is_domain_enabled(CdpDomain::Page));

    let response = dispatcher.handle_request(request(
        2,
        "Page.navigate",
        json!({"url": "https://example.com/"}),
    ));
    assert!(response.error.is_none());
    let result = response.result.expect("result present");
    assert_eq!(result["frameId"], "frame-1");
    assert_eq!(result["loaderId"], "loader-1");
    assert_eq!(
        dispatcher.backend().navigated_urls(),
        &["https://example.com/".to_owned()]
    );

    let events = dispatcher.drain_events();
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.method, "Page.frameNavigated");
    assert_eq!(event.params["frame"]["id"], "frame-1");
    assert_eq!(event.params["frame"]["url"], "https://example.com/");
    assert_eq!(event.params["frame"]["loaderId"], "loader-1");
    assert_eq!(event.params["frame"]["mimeType"], "text/html");
}

#[test]
fn page_navigate_without_enabled_page_emits_no_event() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    let response = dispatcher.handle_request(request(
        1,
        "Page.navigate",
        json!({"url": "https://example.com/"}),
    ));
    assert!(response.error.is_none());
    assert_eq!(dispatcher.drain_events().len(), 0);
}

#[test]
fn page_navigate_invalid_params_returns_invalid_params() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());

    let missing_url = dispatcher.handle_request(request(1, "Page.navigate", json!({})));
    assert_eq!(
        missing_url.error.expect("error present").code,
        INVALID_PARAMS
    );

    let wrong_type = dispatcher.handle_request(request(2, "Page.navigate", json!({"url": 42})));
    assert_eq!(
        wrong_type.error.expect("error present").code,
        INVALID_PARAMS
    );

    let omitted_params = dispatcher.handle_request(request(3, "Page.navigate", json!({})));
    assert_eq!(
        omitted_params.error.expect("error present").code,
        INVALID_PARAMS
    );
    assert_eq!(dispatcher.backend().navigated_urls().len(), 0);
}

#[test]
fn runtime_evaluate_returns_backend_result() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    assert!(
        dispatcher
            .handle_request(request(1, "Runtime.enable", json!({})))
            .error
            .is_none()
    );
    assert!(dispatcher.is_domain_enabled(CdpDomain::Runtime));

    let response = dispatcher.handle_request(request(
        2,
        "Runtime.evaluate",
        json!({"expression": "document.title"}),
    ));
    assert!(response.error.is_none());
    let result = response.result.expect("result present");
    assert_eq!(result["result"]["type"], "string");
    assert_eq!(result["result"]["value"], "document.title");
    assert_eq!(
        dispatcher.backend().evaluated_expressions(),
        &["document.title".to_owned()]
    );
}

#[test]
fn runtime_evaluate_invalid_params_returns_invalid_params() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());

    let missing = dispatcher.handle_request(request(1, "Runtime.evaluate", json!({})));
    assert_eq!(missing.error.expect("error present").code, INVALID_PARAMS);

    let non_string =
        dispatcher.handle_request(request(2, "Runtime.evaluate", json!({"expression": ["a"]})));
    assert_eq!(
        non_string.error.expect("error present").code,
        INVALID_PARAMS
    );
    assert_eq!(dispatcher.backend().evaluated_expressions().len(), 0);
}

#[test]
fn dom_enable_and_get_document_returns_root_summary() {
    let document = DomNodeSummary {
        node_id: 42,
        node_type: 9,
        node_name: "#document".to_owned(),
        local_name: String::new(),
        node_value: String::new(),
        child_node_count: 2,
    };
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new().with_document(document));

    assert!(
        dispatcher
            .handle_request(request(1, "DOM.enable", json!({})))
            .error
            .is_none()
    );
    assert!(dispatcher.is_domain_enabled(CdpDomain::Dom));

    let response = dispatcher.handle_request(request(2, "DOM.getDocument", json!({})));
    assert!(response.error.is_none());
    let result = response.result.expect("result present");
    assert_eq!(result["root"]["nodeId"], 42);
    assert_eq!(result["root"]["nodeType"], 9);
    assert_eq!(result["root"]["nodeName"], "#document");
    assert_eq!(result["root"]["childNodeCount"], 2);
}

#[test]
fn network_enable_and_disable_toggle_domain_state() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    assert!(!dispatcher.is_domain_enabled(CdpDomain::Network));

    let enabled = dispatcher.handle_request(request(1, "Network.enable", json!({})));
    assert!(enabled.error.is_none());
    assert!(dispatcher.is_domain_enabled(CdpDomain::Network));

    let disabled = dispatcher.handle_request(request(2, "Network.disable", json!({})));
    assert!(disabled.error.is_none());
    assert!(!dispatcher.is_domain_enabled(CdpDomain::Network));
}

#[test]
fn unknown_method_returns_method_not_found() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    let response = dispatcher.handle_request(request(5, "Browser.explode", json!({})));
    assert!(response.result.is_none());
    let error = response.error.expect("error present");
    assert_eq!(error.code, METHOD_NOT_FOUND);
    assert!(error.message.contains("Method not found"));
    assert_eq!(response.id, 5);
}

#[test]
fn no_param_methods_reject_non_object_params() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    let response = dispatcher.handle_request(request(1, "Page.enable", json!([])));
    assert_eq!(response.error.expect("error present").code, INVALID_PARAMS);
    assert!(!dispatcher.is_domain_enabled(CdpDomain::Page));

    let null_params = dispatcher.handle_request(request(2, "Page.enable", Value::Null));
    assert!(null_params.error.is_none());
    assert!(dispatcher.is_domain_enabled(CdpDomain::Page));
}

#[test]
fn backend_failures_map_to_internal_error() {
    let mut dispatcher = CdpDispatcher::new(FailingBackend);

    let navigate = dispatcher.handle_request(request(
        1,
        "Page.navigate",
        json!({"url": "https://example.com/"}),
    ));
    let error = navigate.error.expect("error present");
    assert_eq!(error.code, INTERNAL_ERROR);
    assert!(error.message.contains("navigation failed"));

    let evaluate = dispatcher.handle_request(request(
        2,
        "Runtime.evaluate",
        json!({"expression": "boom()"}),
    ));
    assert_eq!(evaluate.error.expect("error present").code, INTERNAL_ERROR);

    let document = dispatcher.handle_request(request(3, "DOM.getDocument", json!({})));
    assert_eq!(document.error.expect("error present").code, INTERNAL_ERROR);
}

#[test]
fn handle_json_round_trips_successful_requests() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    let raw = dispatcher.handle_json(
        r#"{"id":11,"method":"Page.navigate","params":{"url":"https://rust-lang.org/"}}"#,
    );
    let response = parse_response(&raw);
    assert_eq!(response.id, 11);
    assert!(response.error.is_none());
    let result = response.result.expect("result present");
    assert_eq!(result["frameId"], "frame-1");
}

#[test]
fn drain_events_empties_queue_and_keeps_queued_visible() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    assert!(
        dispatcher
            .handle_request(request(1, "Page.enable", json!({})))
            .error
            .is_none()
    );
    assert!(
        dispatcher
            .handle_request(request(
                2,
                "Page.navigate",
                json!({"url": "https://one.example/"}),
            ))
            .error
            .is_none()
    );
    assert!(
        dispatcher
            .handle_request(request(
                3,
                "Page.navigate",
                json!({"url": "https://two.example/"}),
            ))
            .error
            .is_none()
    );

    assert_eq!(dispatcher.queued_events().len(), 2);
    let events: Vec<CdpEvent> = dispatcher.drain_events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].params["frame"]["url"], "https://two.example/");
    assert_eq!(dispatcher.queued_events().len(), 0);
    assert_eq!(dispatcher.drain_events().len(), 0);
}

#[test]
fn mock_backend_defaults_and_accessors_work() {
    let mut dispatcher = CdpDispatcher::new(MockCdpBackend::new());
    let version = dispatcher.backend().browser_version();
    assert_eq!(version.protocol_version, "1.3");
    assert_eq!(dispatcher.backend().list_targets().len(), 1);

    let document = dispatcher.backend().get_document().expect("mock document");
    assert_eq!(document.node_id, 1);
    assert_eq!(document.node_name, "#document");

    dispatcher
        .backend_mut()
        .navigate("about:blank")
        .expect("mock navigate");
    assert_eq!(
        dispatcher.into_backend().navigated_urls(),
        &["about:blank".to_owned()]
    );
}
