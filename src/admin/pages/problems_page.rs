use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, route,
    },
    view::{View, component, view},
};

use super::admin_access::require_admin;
use super::admin_shell::admin_shell;
use super::user_page::{admin_user_page, id};
use crate::action::ForPage;
use crate::admin::sections::AdminSection;
use crate::api_problems::actions::{
    AccountLine, ApiProblemKey, ApiProblemView, list_api_problems, mark_api_problem_fixed,
};
use crate::auth::session::viewer_zone;
use crate::components::confirm_dialog::confirm_dialog;
use crate::components::modal::open_modal_button;
use crate::components::table::{
    Column, TableLayout, table, table_cell, table_detail_row, table_row, table_row_heading,
};
use crate::flash::{Flash, flash_toast, flash_toasts, set_flash, take_flash};
use crate::site::page_title;
use crate::utils::count;
use crate::web::{env, session};

const FLASHES: &[Flash] = &[Flash::ApiProblemFixed];
const CAPTION: &str = "Open API problems";
const EMPTY: &str = "No API problems.";
const NO_FIELD: &str = "—";
const DELETED_ACCOUNT: &str = "Deleted account";

const COLUMNS: [Column; 8] = [
    Column::new("Endpoint"),
    Column::new("Code"),
    Column::new("Field"),
    Column::new("Errors").number(),
    Column::new("Accounts").number(),
    Column::new("First seen").date().wide_only(),
    Column::new("Last seen").date(),
    Column::new("Actions"),
];

#[page("/admin/problems", with(Metadata::new().title(page_title("API problems"))))]
pub async fn admin_problems_page(cx: &Cx) -> Result<impl View> {
    let caller = require_admin(cx).await?;
    let signals = list_api_problems(&env(cx), &caller).await?.for_page()?;
    let toast = flash_toast(cx, take_flash(cx, FLASHES).await?);

    Ok(view! {
        admin_shell(
            user: caller.user.as_ref(),
            section: AdminSection::Problems,
            problems_table(signals: &signals)
            fix_dialogs(signals: &signals)
            flash_toasts(toast: &toast, flashes: FLASHES)
        )
    })
}

#[route(POST "/admin/problems/mark-fixed")]
pub async fn mark_api_problem_fixed_submit(
    cx: &Cx,
    Form(input): Form<ApiProblemKey>,
) -> Result<SeeOther> {
    let caller = require_admin(cx).await?;
    mark_api_problem_fixed(&env(cx), &caller, &input)
        .await?
        .for_page()?;
    set_flash(&session(cx)?, Flash::ApiProblemFixed).await?;

    Ok(see_other(href!(admin_problems_page).resolve(cx)))
}

fn dialog_id(index: usize) -> String {
    format!("mark-fixed-{index}")
}

#[component]
async fn problems_table(cx: &Cx, signals: &[ApiProblemView]) -> Result<impl View> {
    let zone = viewer_zone(cx);
    let [
        endpoint,
        code,
        field,
        errors,
        accounts,
        first_seen,
        last_seen,
        actions,
    ] = COLUMNS;
    let empty = signals.is_empty().then_some(EMPTY);
    let ids: Vec<String> = (0..signals.len()).map(dialog_id).collect();

    Ok(view! {
        table(
            caption: CAPTION,
            columns: &COLUMNS,
            empty: empty,
            layout: TableLayout::Stacked,
            for (signal, dialog) in signals.iter().zip(&ids) {
                table_row(
                    table_row_heading(column: endpoint, (signal.key.endpoint.as_str()))
                    table_cell(column: code, (signal.key.code.as_str()))
                    table_cell(column: field, (field_of(signal)))
                    table_cell(column: errors, (signal.errors().to_string()))
                    table_cell(column: accounts, (signal.accounts().to_string()))
                    table_cell(
                        column: first_seen,
                        (zone.date_time(signal.first_seen_at))
                    )
                    table_cell(column: last_seen, (zone.date_time(signal.last_seen_at)))
                    table_cell(
                        column: actions,
                        open_modal_button(modal_id: dialog.as_str(), "Mark fixed")
                    )
                )
                table_detail_row(columns: &COLUMNS, account_lines(lines: &signal.lines))
            }
        )
    })
}

fn field_of(signal: &ApiProblemView) -> &str {
    match signal.key.field.as_str() {
        "" => NO_FIELD,
        field => field,
    }
}

#[component]
async fn account_lines(cx: &Cx, lines: &[AccountLine]) -> Result<impl View> {
    let links: Vec<Option<(String, &str)>> = lines
        .iter()
        .map(|line| {
            line.account.as_ref().map(|account| {
                let link = href!(admin_user_page, id: account.public_id.as_str()).resolve(cx);
                (link, account.email.as_str())
            })
        })
        .collect();

    Ok(view! {
        <ul class="p-admin__problem-accounts">
            for (line, link) in lines.iter().zip(&links) {
                <li class="p-admin__problem-account">
                    if let Some((link, email)) = link {
                        <a href=(link.as_str())>(*email)</a>
                    } else {
                        (DELETED_ACCOUNT)
                    }
                    " · "
                    <span>(line.client.as_str())</span>
                    " · "
                    <span>(count(line.count, "error", "errors"))</span>
                </li>
            }
        </ul>
    })
}

fn question(signal: &ApiProblemView) -> String {
    format!(
        "Clear {} from {} for {} {}? New errors start a fresh count.",
        count(signal.errors(), "error", "errors"),
        count(signal.accounts(), "account", "accounts"),
        signal.key.endpoint,
        signal.key.code,
    )
}

#[component]
async fn fix_dialogs(cx: &Cx, signals: &[ApiProblemView]) -> Result<impl View> {
    let action = href!(mark_api_problem_fixed_submit).resolve(cx);
    let ids: Vec<String> = (0..signals.len()).map(dialog_id).collect();

    Ok(view! {
        for (signal, dialog) in signals.iter().zip(&ids) {
            confirm_dialog(
                id: dialog.as_str(),
                heading: "Mark fixed",
                confirm_label: "Mark fixed",
                action: Some(action.as_str()),
                <input
                    type="hidden"
                    name="endpoint"
                    value=(signal.key.endpoint.as_str())
                >
                <input type="hidden" name="code" value=(signal.key.code.as_str())>
                <input type="hidden" name="field" value=(signal.key.field.as_str())>
                <p>(question(signal))</p>
            )
        }
    })
}

#[cfg(test)]
mod tests;
