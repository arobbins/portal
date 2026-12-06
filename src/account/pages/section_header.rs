use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use crate::account::area::AccountArea;
use crate::account::tabs::AccountTab;
use crate::admin::sections::AdminSection;
use crate::components::tabs::{tab, tabs};
use crate::layout::page_heading::{PageHeadingVariant, page_heading};

pub struct SubPage {
    pub label: &'static str,
    pub href: String,
    pub current: bool,
}

pub fn tab_pages(tab: AccountTab, active: AccountArea) -> Vec<SubPage> {
    let pages = tab.pages().iter();
    pages
        .map(|page| SubPage {
            label: page.heading(),
            href: page.path(),
            current: active == AccountArea::Page(*page),
        })
        .collect()
}

pub fn admin_pages(active: AccountArea) -> Vec<SubPage> {
    let sections = AdminSection::ALL.into_iter();
    sections
        .map(|section| SubPage {
            label: section.label(),
            href: section.path().to_string(),
            current: active == AccountArea::Admin(section),
        })
        .collect()
}

#[component]
pub async fn section_header(cx: &Cx, title: &str, pages: &[SubPage]) -> Result<impl View> {
    Ok(view! {
        <header class="p-account__section-header">
            page_heading(text: title, variant: PageHeadingVariant::Compact)
            if pages.len() > 1 {
                tabs(
                    label: title,
                    for page in pages {
                        tab(
                            href: page.href.as_str(),
                            active: page.current,
                            (page.label)
                        )
                    }
                )
            }
        </header>
    })
}
