pub fn safe_return_path(path: &str) -> &str {
    let is_local = path.starts_with('/')
        && !path.starts_with("//")
        && !path.contains('\\')
        && !path.chars().any(|character| character.is_ascii_control());
    if is_local { path } else { "/" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_on_this_site_are_kept() {
        assert_eq!(
            safe_return_path("/account/settings/devices"),
            "/account/settings/devices"
        );
        assert_eq!(safe_return_path("/pricing?price=x"), "/pricing?price=x");
        for unsafe_path in [
            "",
            "account",
            "https://evil.example",
            "//evil.example",
            "/\\evil.example",
            "/\t/evil.example",
            "/\n/evil.example",
            "/\r/evil.example",
            "/\u{7f}/evil.example",
        ] {
            assert_eq!(safe_return_path(unsafe_path), "/", "{unsafe_path:?}");
        }
    }
}
