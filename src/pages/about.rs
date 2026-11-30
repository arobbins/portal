use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{View, view},
};

use crate::layout::page_heading::page_heading;
use crate::site::page_title;

#[page("/about", with(Metadata::new().title(page_title("About"))))]
pub async fn about_page(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <section class="l-contain l-skinny">
            page_heading(text: "About")
            <p>
                "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Curabitur id massa quam."
            </p>
            <p>
                "Vestibulum ut libero risus. Ut ac nulla vitae sapien iaculis euismod eu quis massa. Aliquam "
                <a href="/">"condimentum vitae"</a>
                " dolor vel laoreet. Phasellus mattis molestie commodo. Praesent et nibh odio. Pellentesque eget fermentum lacus."
            </p>
            <p>
                "Etiam accumsan leo eget "
                <a href="/">"euismod dictum"</a>
                ". In euismod a augue vitae accumsan. Quisque ac vestibulum enim."
            </p>
            <p>
                "Curabitur urna magna, ornare quis ante vitae, ornare porttitor dolor. Integer feugiat dignissim dui non lacinia. Maecenas tempus volutpat justo vitae vehicula. Vivamus ipsum tortor, lobortis a facilisis ut, volutpat a ipsum. Ut pellentesque lectus sit amet tellus interdum tincidunt. Praesent laoreet velit "
                <a href="/">"non posuere euismod"</a>
                ". Integer egestas, eros in aliquet porta, purus lacus eleifend sapien, a scelerisque elit massa ac odio. Aliquam at velit a tortor viverra commodo in non dolor. Aenean eget tempus elit, non vulputate ipsum. Integer dignissim dictum lacus vitae suscipit. Nullam sodales ex id elit luctus eleifend. Phasellus varius, ipsum quis venenatis faucibus, ex nisi accumsan ex, at congue turpis quam in lorem. Sed rutrum lacinia finibus."
            </p>
            <ul>
                <li>"List one"</li>
                <li>"List two"</li>
                <li>"List threee"</li>
            </ul>
        </section>
    })
}
