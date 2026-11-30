pub const SITE_NAME: &str = "Webserver";

pub fn page_title(title: &str) -> String {
    format!("{title} · {SITE_NAME}")
}
