use topcoat::{
    Result,
    asset::{AssetBundle, RouterBuilderAssetExt},
    context::Cx,
    router::{
        Router, RouterBuilderDiscoverExt, Slot, StatusCode,
        error::{NotFoundError, not_found},
        layout, page,
    },
    runtime::RuntimeLayer,
    view::{View, error_boundary, view},
};

use crate::layout::{footer::footer, header::header};
use topcoat::metadata::Metadata;

use crate::assets::{PASSKEYS_SCRIPT, STYLESHEET, THEME_SCRIPT, TIME_ZONE_SCRIPT};
use crate::env::App;
use crate::pages::not_found::not_found_page;
use crate::terms::pages::terms_banner::terms_banner;
use crate::web::globals;
use topcoat::router::TrustedProxies;

pub fn router(app: App, assets: AssetBundle) -> Router {
    let trusted_proxy_hops = app.config.trusted_proxy_hops;
    let mut builder = Router::builder().discover().with(app);

    if let Some(hops) = trusted_proxy_hops {
        builder = builder.trusted_proxies(TrustedProxies::new().nearest(hops));
    }

    builder.assets(assets).layer(RuntimeLayer::new()).build()
}

#[page(* "/{*rest}", with(Metadata::new().title(page_title("Page not found"))))]
async fn unknown_page(cx: &Cx) -> Result<()> {
    Err(not_found().into())
}

pub const SITE_NAME: &str = "Webserver";

pub fn page_title(title: &str) -> String {
    format!("{title} · {SITE_NAME}")
}

#[layout("/", with(Metadata::new().title(SITE_NAME)))]
async fn root_layout(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let globals = globals(cx);
    let theme = globals.theme;

    Ok(view! {
        <!DOCTYPE html>
        <html lang="en" data-theme=(theme.as_str())>
            <head>
                topcoat::metadata::tags()
                <meta name="color-scheme" content=(theme.color_scheme())>
                <link href=(STYLESHEET) rel="stylesheet">
                <script src=(THEME_SCRIPT)></script>
                <script src=(PASSKEYS_SCRIPT) defer=(true)></script>
                <script src=(TIME_ZONE_SCRIPT) defer=(true)></script>
                topcoat::runtime::script()
            </head>
            <body class="l-flex-col">
                header()
                terms_banner()
                <main class="l-contain l-flex-1">
                    error_boundary(
                        fallback: |error| {
                            if error.downcast_ref::<NotFoundError>().is_none() {
                                return Err(error);
                            }

                            Ok(
                                view! {
                                    (StatusCode::NOT_FOUND)
                                    not_found_page()
                                },
                            )
                        },
                        (slot)
                    )
                </main>
                footer()
                topcoat::dev::script()
            </body>
        </html>
    })
}
