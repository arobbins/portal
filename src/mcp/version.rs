use axum::http::HeaderMap;

pub const MODERN_VERSION: &str = "2026-07-28";
pub const LEGACY_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
pub const PROTOCOL_VERSION_META: &str = "io.modelcontextprotocol/protocolVersion";
const PROTOCOL_VERSION_HEADER: &str = "mcp-protocol-version";
const METHOD_HEADER: &str = "mcp-method";
const NAME_HEADER: &str = "mcp-name";

pub fn supported_versions() -> Vec<&'static str> {
    std::iter::once(MODERN_VERSION)
        .chain(LEGACY_VERSIONS)
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpHeaders {
    pub protocol_version: Option<String>,
    pub method: Option<String>,
    pub name: Option<String>,
}

impl McpHeaders {
    pub fn read(headers: &HeaderMap) -> Self {
        let value = |name: &str| {
            headers
                .get(name)
                .map(|value| value.to_str().unwrap_or_default().to_string())
        };
        Self {
            protocol_version: value(PROTOCOL_VERSION_HEADER),
            method: value(METHOD_HEADER),
            name: value(NAME_HEADER),
        }
    }

    pub fn modern_version(&self) -> Option<&str> {
        self.protocol_version
            .as_deref()
            .filter(|version| !LEGACY_VERSIONS.contains(version))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_legacy_or_missing_version_header_is_served_as_before() {
        let with = |version: Option<&str>| McpHeaders {
            protocol_version: version.map(str::to_string),
            ..McpHeaders::default()
        };

        assert_eq!(with(None).modern_version(), None);
        assert_eq!(with(Some("2025-06-18")).modern_version(), None);
        assert_eq!(
            with(Some(MODERN_VERSION)).modern_version(),
            Some(MODERN_VERSION)
        );
        assert_eq!(
            with(Some("2030-01-01")).modern_version(),
            Some("2030-01-01")
        );
    }

    #[test]
    fn headers_are_read_case_insensitively_and_bad_values_become_empty() {
        let mut headers = HeaderMap::new();
        headers.insert("MCP-Protocol-Version", "2026-07-28".parse().unwrap());
        headers.insert("Mcp-Method", "tools/call".parse().unwrap());
        headers.insert(
            "Mcp-Name",
            axum::http::HeaderValue::from_bytes(b"caf\xc3\xa9").unwrap(),
        );

        let read = McpHeaders::read(&headers);

        assert_eq!(read.protocol_version.as_deref(), Some("2026-07-28"));
        assert_eq!(read.method.as_deref(), Some("tools/call"));
        assert_eq!(read.name.as_deref(), Some(""));
    }
}
