#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a build script stops the build by panicking"
)]

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use lightningcss::bundler::{Bundler, FileProvider};
use lightningcss::stylesheet::{MinifyOptions, ParserFlags, ParserOptions, PrinterOptions};
use lightningcss::targets::{Browsers, Targets};

const FONTS_DIR: &str = "assets/fonts";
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
    let fs = FileProvider::new();
    let options = ParserOptions {
        flags: ParserFlags::CUSTOM_MEDIA,
        ..ParserOptions::default()
    };
    let mut bundler = Bundler::new(&fs, None, options);
    let mut stylesheet = bundler
        .bundle(Path::new("assets/css/app.css"))
        .expect("failed to bundle css");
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

    std::fs::create_dir_all("assets/dist").expect("failed to create assets/dist");
    let css = with_font_versions(output.code) + &token_samples();
    std::fs::write("assets/dist/app.css", css).expect("failed to write bundle");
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
