use std::sync::OnceLock;

use crate::api::catalog::Endpoint;
use crate::api::tool::Tool;

pub const FEEDBACK_TOOL_ID: &str = "send-feedback";

static TOOLS: OnceLock<Vec<Tool>> = OnceLock::new();

pub fn register_tools(build: fn() -> Vec<Tool>) {
    TOOLS.get_or_init(build);
}

#[expect(
    clippy::panic,
    reason = "a server that never registered its tools must not start"
)]
pub fn tools() -> &'static [Tool] {
    #[cfg(test)]
    crate::server::tools::register();
    match TOOLS.get() {
        Some(tools) => tools,
        None => panic!("the tools are registered at startup"),
    }
}

pub fn endpoints() -> Vec<&'static Endpoint> {
    tools().iter().map(|tool| &tool.endpoint).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::describe::has_body;

    #[test]
    fn endpoint_ids_are_unique_and_each_method_and_path_is_used_once() {
        let endpoints = endpoints();
        for endpoint in &endpoints {
            assert_eq!(
                endpoints
                    .iter()
                    .filter(|other| other.id == endpoint.id)
                    .count(),
                1,
                "{}",
                endpoint.id
            );
            assert_eq!(
                endpoints
                    .iter()
                    .filter(|other| other.method == endpoint.method && other.path == endpoint.path)
                    .count(),
                1,
                "{} {}",
                endpoint.method.as_str(),
                endpoint.path
            );
            assert!(endpoint.path.starts_with("/api/v1/"));
        }
    }

    #[test]
    fn only_requests_with_a_body_document_one() {
        for endpoint in endpoints() {
            assert_eq!(endpoint.request.is_some(), has_body(endpoint.method));
            assert_eq!(
                endpoint.example_request.is_some(),
                has_body(endpoint.method)
            );
        }
    }
}
