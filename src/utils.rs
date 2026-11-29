pub fn checkbox<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Checked {
        Flag(bool),
        Text(String),
    }

    Ok(
        match <Checked as serde::Deserialize>::deserialize(deserializer)? {
            Checked::Flag(flag) => flag,
            Checked::Text(text) => matches!(text.as_str(), "on" | "true"),
        },
    )
}

pub fn count(n: i64, one: &str, many: &str) -> String {
    let noun = if n == 1 { one } else { many };
    format!("{n} {noun}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_say_one_thing_or_several_things() {
        assert_eq!(super::count(1, "device", "devices"), "1 device");
        assert_eq!(super::count(0, "device", "devices"), "0 devices");
        assert_eq!(super::count(2, "passkey", "passkeys"), "2 passkeys");
    }
}
