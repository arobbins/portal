use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use crate::components::panel::panel_footer;

#[component]
pub async fn signed_in_as(cx: &Cx, account: &str) -> Result<impl View> {
    Ok(view! {
        panel_footer(
            "Signed in as "
            <strong>(account)</strong>
        )
    })
}
