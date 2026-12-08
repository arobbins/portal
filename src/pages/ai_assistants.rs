mod assistants;

use axum::http::{
    HeaderValue,
    header::{CACHE_CONTROL, VARY},
};
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{href, page, response::response_headers},
    view::{View, component, view},
};

use crate::components::code_block::{code_block, code_panel};
use crate::components::copy_field::{CopyFieldVariant, copy_field};
use crate::components::notice::notice;
use crate::components::tone::Tone;
use crate::layout::docs_sidebar::{DocsNavGroup, DocsNavLink, docs_sidebar};
use crate::layout::page_heading::{PageHeadingVariant, page_heading};
use crate::pages::api_docs::api_docs_page;
use crate::pages::skill_md::{CACHED_FOR_AN_HOUR, NEEDS_PRO, mcp_address, skill_md};
use crate::site::{SITE_NAME, page_title};
use crate::web::app;
use assistants::{ASSISTANTS, Assistant};

pub const HEADING: &str = "Connect an AI assistant";
const OTHER_ANCHOR: &str = "other-assistants";

fn nav_groups(cx: &Cx) -> Vec<DocsNavGroup> {
    let assistants = ASSISTANTS
        .iter()
        .map(|assistant| DocsNavLink::new(format!("#{}", assistant.anchor), assistant.name))
        .chain(std::iter::once(DocsNavLink::new(
            format!("#{OTHER_ANCHOR}"),
            "Other assistants",
        )))
        .collect();
    vec![
        DocsNavGroup {
            name: "Assistants".to_string(),
            links: assistants,
        },
        DocsNavGroup {
            name: "Developers".to_string(),
            links: vec![DocsNavLink::new(
                href!(api_docs_page).resolve(cx),
                "API reference",
            )],
        },
    ]
}

#[page("/docs/ai-assistants", with(Metadata::new().title(page_title(HEADING))))]
pub async fn ai_assistants_page(cx: &Cx) -> Result<impl View> {
    let address = mcp_address(cx);
    let groups = nav_groups(cx);
    let headers = response_headers(cx);
    headers.append(CACHE_CONTROL, HeaderValue::from_static(CACHED_FOR_AN_HOUR));
    headers.append(VARY, HeaderValue::from_static("Cookie"));

    Ok(view! {
        <div class="l-docs p-ai-assistants">
            docs_sidebar(
                title: "AI assistants",
                subtitle: "Connect over MCP",
                nav_label: "AI assistants",
                groups: &groups
            )
            <div class="l-docs__main">
                <section
                    class="l-docs__section l-docs__section--first l-docs__section--single"
                >
                    <div class="l-docs__prose">
                        page_heading(
                            text: HEADING,
                            variant: PageHeadingVariant::Compact
                        )
                        <p class="a-lead">
                            "Use your account from the AI assistant you already use. Add this address as a remote MCP server, sign in in your browser and choose what the assistant may do."
                        </p>
                        copy_field(
                            label: "MCP address",
                            id: "mcp-address",
                            value: &address,
                            variant: CopyFieldVariant::Text,
                            button_label: Some("Copy address")
                        )
                        notice(tone: Tone::Info, (NEEDS_PRO))
                    </div>
                </section>
                #[key(assistant.anchor)]
                for assistant in &ASSISTANTS {
                    assistant_section(assistant: assistant, address: &address)
                }
                other_assistants_section()
            </div>
        </div>
    })
}

#[component]
async fn assistant_section(cx: &Cx, assistant: &Assistant, address: &str) -> Result<impl View> {
    let server = SITE_NAME.to_lowercase();
    let example = assistant
        .example
        .as_ref()
        .map(|example| (example, example.filled(address, &server)));
    let class = if example.is_some() {
        "l-docs__section"
    } else {
        "l-docs__section l-docs__section--single"
    };

    Ok(view! {
        <section class=(class) id=(assistant.anchor)>
            <div class="l-docs__prose">
                <h2 class="p-ai-assistants__heading">(assistant.name)</h2>
                <ol class="p-ai-assistants__steps">
                    #[key(*step)]
                    for step in assistant.steps {
                        <li>(*step)</li>
                    }
                </ol>
            </div>
            if let Some((example, code)) = &example {
                <div class="l-docs__aside">
                    code_panel(
                        title: example.title,
                        code_block(code: code, language: example.language)
                    )
                </div>
            }
        </section>
    })
}

#[component]
async fn other_assistants_section(cx: &Cx) -> Result<impl View> {
    let skill = href!(skill_md).resolve(cx);
    let prompt = format!("Read {} and set up {SITE_NAME}", app(cx).url(&skill));

    Ok(view! {
        <section class="l-docs__section l-docs__section--single" id=(OTHER_ANCHOR)>
            <div class="l-docs__prose">
                <h2 class="p-ai-assistants__heading">"Other assistants"</h2>
                <p>
                    "Any assistant that connects to remote MCP servers with sign-in works: add the MCP address and sign in when it asks. Or tell your agent:"
                </p>
                <blockquote class="p-ai-assistants__prompt">(prompt)</blockquote>
                <p>
                    "It reads "
                    <a href=(skill.as_str())>"SKILL.md"</a>
                    ", which says how to connect and what each tool does."
                </p>
            </div>
        </section>
    })
}
