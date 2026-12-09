use std::sync::Arc;

use super::*;
use crate::api::scope::ApiScope;
use crate::ids::ApiTokenId;
use crate::user::model::User;

fn caller(scopes: Vec<ApiScope>) -> Caller {
    Caller::api_token(
        Arc::new(User::default_for_tests()),
        ApiTokenId::new(1),
        scopes,
    )
}

fn full_scope() -> Caller {
    caller(ApiScope::ALL.to_vec())
}

fn listed() -> Vec<Value> {
    list_tools(Some(&full_scope()))["tools"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn a_token_only_sees_the_tools_its_scopes_allow() {
    let names = |scopes| {
        list_tools(Some(&caller(scopes)))["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        names(vec![ApiScope::ProfileRead]),
        vec![
            "get_profile",
            "get_newsletters",
            "send_feedback",
            "list_plans"
        ]
    );
    assert_eq!(
        names(vec![ApiScope::ProfileWrite]),
        vec![
            "get_profile",
            "update_profile",
            "get_newsletters",
            "update_newsletters",
            "send_feedback",
            "list_plans"
        ]
    );
    assert_eq!(names(vec![]), vec!["send_feedback", "list_plans"]);
    assert_eq!(
        names(vec![ApiScope::BillingWrite]),
        vec![
            "send_feedback",
            "list_plans",
            "get_billing",
            "start_checkout"
        ]
    );
}

#[test]
fn a_paused_app_still_lists_the_tools_its_scopes_allow() {
    use crate::action::ConnectedApp;
    use crate::entitlement::Features;
    use crate::ids::ConnectionId;
    let connected = ConnectedApp {
        connection_id: ConnectionId::new(1),
        public_id: "app_test".to_string(),
        scopes: vec![ApiScope::ProfileRead],
        label: "Claude (claude.ai)".to_string(),
    };
    let paused = Caller::connected_app(Arc::new(User::default_for_tests()), connected);
    let working = paused.clone().with_features(Features::all());

    assert_eq!(paused.features, Features::NONE);
    assert_eq!(list_tools(Some(&paused)), list_tools(Some(&working)));
    assert_eq!(
        list_tools(Some(&paused))["tools"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn every_tool_has_an_object_input_and_output_schema() {
    for tool in tools() {
        let described = describe(tool);
        assert_eq!(
            described["inputSchema"]["type"],
            "object",
            "{}",
            tool.name()
        );
        assert_eq!(
            described["outputSchema"]["type"],
            "object",
            "{}",
            tool.name()
        );
    }
}

#[test]
fn every_tool_has_a_title_and_annotations_from_what_its_action_does() {
    let expected = [
        ("get_profile", true, true),
        ("update_profile", false, true),
        ("get_newsletters", true, true),
        ("update_newsletters", false, true),
        ("send_feedback", false, false),
        ("list_plans", true, true),
        ("get_billing", true, true),
        ("start_checkout", false, false),
    ];
    let tools = listed();
    assert_eq!(tools.len(), expected.len());

    for (name, read_only, idempotent) in expected {
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        let hints = &tool["annotations"];
        assert!(!tool["title"].as_str().unwrap().is_empty(), "{name}");
        assert_eq!(hints["readOnlyHint"], read_only, "{name}");
        assert_eq!(hints["destructiveHint"], false, "{name}");
        assert_eq!(hints["idempotentHint"], idempotent, "{name}");
        assert_eq!(hints["openWorldHint"], false, "{name}");
    }
    let profile = tools.iter().find(|tool| tool["name"] == "get_profile");
    assert_eq!(profile.unwrap()["title"], "Get your profile");
}

#[test]
fn only_reading_actions_are_declared_read_only() {
    for tool in tools() {
        let reads = tool.endpoint.method == crate::api::catalog::HttpMethod::Get;
        assert_eq!(tool.effect.read_only(), reads, "{}", tool.name());
    }
}

#[test]
fn tool_schemas_are_self_contained_and_names_are_short_and_plain() {
    let text = serde_json::to_string(&list_tools(Some(&full_scope()))).unwrap();
    assert!(!text.contains("$ref"), "{text}");
    assert!(!text.contains("$defs"), "{text}");

    for tool in listed() {
        let name = tool["name"].as_str().unwrap();
        assert!((1..=64).contains(&name.len()), "{name}");
        assert!(
            name.bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
            "{name}"
        );
    }
}

#[test]
fn every_structured_result_is_also_returned_as_json_text() {
    for tool in tools() {
        let example = tool.endpoint.example_response.clone();
        let Answer::Result(result) = tool_answer(ToolOutcome::Success(example.clone()), None)
        else {
            panic!("{} should answer with a result", tool.name());
        };
        let text = result["content"][0]["text"].as_str().unwrap();

        assert_eq!(result["content"][0]["type"], "text", "{}", tool.name());
        assert_eq!(result["structuredContent"], example, "{}", tool.name());
        assert_eq!(
            serde_json::from_str::<Value>(text).unwrap(),
            example,
            "{}",
            tool.name()
        );
    }
}
