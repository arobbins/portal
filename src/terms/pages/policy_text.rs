use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

pub const TERMS_TEXT: &str = include_str!("../text/terms.md");
pub const PRIVACY_TEXT: &str = include_str!("../text/privacy.md");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block<'a> {
    Heading(&'a str),
    Paragraph(String),
}

pub fn blocks(text: &str) -> Vec<Block<'_>> {
    text.split("\n\n")
        .map(str::trim)
        .filter(|block| !block.is_empty())
        .map(|block| match block.strip_prefix("## ") {
            Some(heading) => Block::Heading(heading.trim()),
            None => Block::Paragraph(block.split_whitespace().collect::<Vec<_>>().join(" ")),
        })
        .collect()
}

#[component]
pub async fn policy_text(cx: &Cx, text: &'static str) -> Result<impl View> {
    let blocks = blocks(text);

    Ok(view! {
        <div class="p-policy__text">
            #[key(index)]
            for (index, block) in blocks.iter().enumerate() {
                match block {
                    Block::Heading(heading) => <h2 class="p-policy__heading">
                        (*heading)
                    </h2>,
                    Block::Paragraph(paragraph) => <p>(paragraph.as_str())</p>,
                }
            }
        </div>
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_text_is_marked_for_replacing() {
        for text in [TERMS_TEXT, PRIVACY_TEXT] {
            let first = blocks(text).into_iter().next();
            assert!(
                matches!(first, Some(Block::Paragraph(ref paragraph)) if paragraph.starts_with("Replace before launch:"))
            );
        }
    }

    #[test]
    fn headings_and_paragraphs_are_split_on_blank_lines() {
        assert_eq!(
            blocks("One\nline.\n\n## Title\n\nTwo."),
            vec![
                Block::Paragraph("One line.".to_string()),
                Block::Heading("Title"),
                Block::Paragraph("Two.".to_string()),
            ]
        );
    }
}
