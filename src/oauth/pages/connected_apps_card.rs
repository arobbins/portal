use topcoat::{
    Result,
    context::Cx,
    router::href,
    view::{View, component, view},
};

use super::disconnect_route::disconnect_app_submit;
use crate::account::tabs::{AccountPage, AccountSection};
use crate::action::{ForPage, ID_FIELD, require_entitled_browser_caller};
use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::card::{card, card_body, card_header};
use crate::components::confirm_dialog::confirm_dialog;
use crate::components::copy_field::{CopyFieldVariant, copy_field};
use crate::components::modal::open_modal_button;
use crate::components::notice::notice;
use crate::components::property_list::{PropertyTag, property, property_list};
use crate::components::tone::Tone;
use crate::entitlement::Feature;
use crate::oauth::actions::{Connection, list_connected_apps};
use crate::oauth::app_label;
use crate::oauth::authorize::mcp_resource;
use crate::permission::Permission;
use crate::routes::{AI_ASSISTANTS_PATH, APP_PARAM, PRICING_PATH};
use crate::time_zone::Zone;
use crate::web::env;

const DISCONNECT_MODAL: &str = "disconnect-app";
const PAUSED: &str = "Paused";

struct AppRow {
    id: String,
    name: String,
    label: String,
    tags: Vec<PropertyTag>,
    detail: String,
}

impl AppRow {
    fn new(connection: &Connection, zone: &Zone, paused: bool) -> Self {
        let last_used = zone.last_used(connection.last_used_at);
        Self {
            id: connection.id.clone(),
            name: connection.name.clone(),
            label: app_label(&connection.name, &connection.return_host),
            tags: paused
                .then(|| PropertyTag::new(PAUSED, Tone::Warning))
                .into_iter()
                .chain(
                    connection
                        .scopes
                        .iter()
                        .map(|scope| PropertyTag::new(scope.label(), Tone::Neutral)),
                )
                .collect(),
            detail: format!(
                "Returns to {} · Connected {} · {last_used}",
                connection.return_host,
                zone.date(connection.connected_at),
            ),
        }
    }
}

#[component]
pub async fn connected_apps_card(cx: &Cx) -> Result<impl View> {
    let caller = require_entitled_browser_caller(cx).await?;
    let connections = list_connected_apps(&env(cx), &caller).await?.for_page()?;
    let zone = caller.user.zone();
    let paused = caller.lacks_feature_for(Permission::ConnectApps);
    let address = mcp_resource(&env(cx));
    let rows: Vec<AppRow> = connections
        .iter()
        .map(|connection| AppRow::new(connection, &zone, paused))
        .collect();

    Ok(view! {
        card(
            id: Some(AccountSection::ConnectedApps.anchor()),
            card_header(title: "Connected apps")
            card_body(
                <p>
                    "AI assistants you've connected to your account. Each one can do only what you allowed when you connected it, until you disconnect it."
                </p>
                mcp_address_field(address: &address)
                if paused {
                    upgrade_notice()
                }
                if rows.is_empty() {
                    if !paused {
                        <p>"No apps connected."</p>
                    }
                } else {
                    property_list(
                        #[key(row.id.as_str())]
                        for row in &rows {
                            app_item(row: row)
                        }
                    )
                }
            )
        )
        #[key(row.id.as_str())]
        for row in &rows {
            disconnect_dialog(row: row)
        }
    })
}

#[component]
async fn mcp_address_field(cx: &Cx, address: &str) -> Result<impl View> {
    Ok(view! {
        copy_field(
            label: "MCP address",
            id: "mcp-address",
            value: address,
            variant: CopyFieldVariant::Text,
            button_label: Some("Copy address")
        )
        <p><a href=(AI_ASSISTANTS_PATH)>"How do I connect an assistant?"</a></p>
    })
}

#[component]
async fn upgrade_notice(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        notice(tone: Tone::Warning, (Feature::ConnectedApps.upgrade_notice()))
        <p>
            button(
                variant: ButtonVariant::Secondary,
                size: ButtonSize::Sm,
                href: Some(PRICING_PATH),
                "See plans"
            )
        </p>
    })
}

fn app_activity_path(connection: &str) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair(APP_PARAM, connection)
        .finish();
    format!(
        "{}?{query}#{}",
        AccountPage::Devices.path(),
        AccountSection::Activity.anchor()
    )
}

#[component]
async fn app_item(cx: &Cx, row: &AppRow) -> Result<impl View> {
    let modal = format!("{DISCONNECT_MODAL}-{}", row.id);
    let activity = app_activity_path(&row.id);

    Ok(view! {
        property(
            name: row.name.as_str(),
            tags: &row.tags,
            detail: Some(row.detail.as_str()),
            button(
                variant: ButtonVariant::Secondary,
                size: ButtonSize::Sm,
                href: Some(activity.as_str()),
                "View activity"
            )
            open_modal_button(modal_id: modal.as_str(), "Disconnect app")
        )
    })
}

#[component]
async fn disconnect_dialog(cx: &Cx, row: &AppRow) -> Result<impl View> {
    let modal = format!("{DISCONNECT_MODAL}-{}", row.id);
    let action = href!(disconnect_app_submit).resolve(cx);

    Ok(view! {
        confirm_dialog(
            id: &modal,
            heading: "Disconnect app",
            confirm_label: "Disconnect app",
            action: Some(&action),
            <input type="hidden" name=(ID_FIELD) value=(row.id.as_str())>
            <p>
                "Disconnect "
                <strong>(row.label.as_str())</strong>
                "? It will stop working right away and has to sign in again to reconnect."
            </p>
        )
    })
}
