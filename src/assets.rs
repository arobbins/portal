#[cfg(test)]
use topcoat::asset::AssetBundle;
use topcoat::asset::{Asset, asset};

pub const STYLESHEET: Asset = asset!("../assets/dist/app.css");
pub const THEME_SCRIPT: Asset = asset!("../assets/js/theme.js");
pub const PASSKEYS_SCRIPT: Asset = asset!("../assets/js/passkeys.js");
pub const TIME_ZONE_SCRIPT: Asset = asset!("../assets/js/time-zone.js");
pub const DOCS_NAV_SCRIPT: Asset = asset!("../assets/js/docs-nav.js");
pub const DIALOG_LINK_SCRIPT: Asset = asset!("../assets/js/dialog-link.js");

#[cfg(test)]
pub fn bundle_for_tests() -> AssetBundle {
    AssetBundle::load_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/target/debug/assets"))
        .expect("missing asset bundle: run `topcoat asset bundle` before `cargo test`")
}
