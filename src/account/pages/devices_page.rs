use topcoat::{
    Result,
    context::Cx,
    router::request,
    view::{View, component, view},
};

use crate::activity::pages::activity_card::activity_card;
use crate::devices::pages::devices_card::devices_card;
use crate::flash::{Flash, flash_toast, flash_toasts, take_flash};
use crate::routes::APP_PARAM;

const FLASHES: &[Flash] = &[Flash::DeviceSignedOut, Flash::OtherDevicesSignedOut];

#[component]
pub async fn devices_page(cx: &Cx) -> Result<impl View> {
    let toast = flash_toast(cx, take_flash(cx, FLASHES).await?);
    let app = app_param(cx);

    Ok(view! {
        <div class="p-account__sub-page-content">
            devices_card()
            activity_card(app: app.as_deref())
            flash_toasts(toast: &toast, flashes: FLASHES)
        </div>
    })
}

fn app_param(cx: &Cx) -> Option<String> {
    let query = request::uri(cx).query().unwrap_or_default();
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(name, _)| name == APP_PARAM)
        .map(|(_, value)| value.into_owned())
}
