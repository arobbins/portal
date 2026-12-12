#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a build script stops the build by panicking"
)]

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use lightningcss::rules::CssRule;
use lightningcss::stylesheet::{
    MinifyOptions, ParserFlags, ParserOptions, PrinterOptions, StyleSheet,
};
use lightningcss::targets::{Browsers, Targets};

const ENTRY: &str = "assets/css/app.css";
const FONTS_DIR: &str = "assets/fonts";
const BUNDLE: &str = "assets/dist/app.css";
const TOKEN_SAMPLES: [(&str, &str); 4] = [
    ("color-", "background-color"),
    ("space-", "width"),
    ("text-", "font-size"),
    ("radius-", "border-radius"),
];

fn main() {
    println!("cargo:rerun-if-changed=assets/css");
    println!("cargo:rerun-if-changed={FONTS_DIR}");
    println!("cargo:rerun-if-changed=migrations");

    let targets = Targets::from(Browsers {
        chrome: Some(123 << 16),
        firefox: Some(120 << 16),
        safari: Some((17 << 16) | (5 << 8)),
        ..Browsers::default()
    });
    let source = combined_css();
    let options = ParserOptions {
        filename: ENTRY.to_string(),
        flags: ParserFlags::CUSTOM_MEDIA,
        ..ParserOptions::default()
    };
    let mut stylesheet = StyleSheet::parse(&source, options)
        .unwrap_or_else(|error| panic!("failed to parse css: {error}"));
    assert!(
        !stylesheet
            .rules
            .0
            .iter()
            .any(|rule| matches!(rule, CssRule::Import(_))),
        "{ENTRY}: an @import is left after combining, so it wasn't on a line of its own: \
         write each import as its own `@import \"file\";` line"
    );
    stylesheet
        .minify(MinifyOptions {
            targets,
            ..MinifyOptions::default()
        })
        .expect("failed to minify css");

    let output = stylesheet
        .to_css(PrinterOptions {
            minify: true,
            targets,
            ..Default::default()
        })
        .expect("failed to serialize css");

    write_bundle(with_font_versions(output.code) + &token_samples());
}

fn write_bundle(css: String) {
    if std::fs::read_to_string(BUNDLE).is_ok_and(|current| current == css) {
        return;
    }
    std::fs::create_dir_all("assets/dist").expect("failed to create assets/dist");
    let partial = format!("assets/dist/app.css.{}.partial", std::process::id());
    std::fs::write(&partial, css).expect("failed to write bundle");
    std::fs::rename(&partial, BUNDLE).expect("failed to replace bundle");
}

fn combined_css() -> String {
    let entry = std::fs::read_to_string(ENTRY).expect("failed to read app.css");
    let folder = Path::new(ENTRY).parent().expect("app.css is in a folder");
    let mut css = String::new();
    for line in entry.lines() {
        if !line.trim_start().starts_with("@import") {
            css.push_str(line);
            css.push('\n');
            continue;
        }
        let file = import_path(line).unwrap_or_else(|| {
            panic!(
                "{ENTRY}: build.rs combines only plain `@import \"file\";` lines, \
                 so it can't handle `{line}` (media, layer or supports conditions, \
                 url() or another form): import the file plainly instead"
            )
        });
        css.push_str(&imported_css(&folder.join(file)));
        css.push('\n');
    }
    css
}

fn import_path(line: &str) -> Option<&str> {
    let quoted = line.trim().strip_prefix("@import")?.trim_start();
    let file = quoted.strip_prefix('"')?.strip_suffix("\";")?;
    (!file.is_empty() && !file.contains('"')).then_some(file)
}

fn imported_css(path: &Path) -> String {
    println!("cargo:rerun-if-changed={}", path.display());
    let css = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    assert!(
        !css.contains("@import"),
        "{}: build.rs combines only the imports in {ENTRY}, so an imported file \
         can't import another: import it from {ENTRY} instead",
        path.display()
    );
    css
}

fn token_samples() -> String {
    let variables =
        std::fs::read_to_string("assets/css/variables.css").expect("failed to read variables");
    let mut names: Vec<&str> = variables.lines().filter_map(token_name).collect();
    names.sort_unstable();
    names.dedup();
    names.into_iter().filter_map(token_sample).collect()
}

fn token_name(line: &str) -> Option<&str> {
    let (name, _) = line.trim_start().strip_prefix("--")?.split_once(':')?;
    Some(name)
}

fn token_sample(name: &str) -> Option<String> {
    let (_, property) = TOKEN_SAMPLES
        .iter()
        .find(|(prefix, _)| name.starts_with(prefix))?;
    Some(format!(
        ".p-styleguide__token--{name}{{{property}:var(--{name})}}"
    ))
}

fn with_font_versions(mut css: String) -> String {
    let fonts = std::fs::read_dir(FONTS_DIR).expect("failed to list fonts");
    for font in fonts {
        let font = font.expect("failed to read a font entry");
        let name = font.file_name().to_string_lossy().into_owned();
        let bytes = std::fs::read(font.path()).expect("failed to read a font");
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let address = format!("url(/{FONTS_DIR}/{name}");
        let versioned = format!("{address}?v={:016x}", hasher.finish());
        css = css.replace(&format!("{address})"), &format!("{versioned})"));
    }
    css
}
