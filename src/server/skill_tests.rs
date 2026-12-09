use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use sqlx::PgPool;
use tower::ServiceExt;

use super::tests::test_app_with;
use crate::api::browser_task::browser_tasks;
use crate::api::registry::tools;
use crate::env::App;
use crate::pages::skill_md::ASK_FIRST;
use crate::routes::AI_ASSISTANTS_PATH;
use crate::state_machines::testing::{Browser, assets};
use crate::user::testing::{TEST_PASSWORD, active_user};

async fn text(app: &Router, path: &str) -> (HeaderMap, String) {
    let request = Request::get(path)
        .header("host", "localhost")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (headers, String::from_utf8(bytes.to_vec()).unwrap())
}

#[sqlx::test]
async fn skill_md_sets_an_agent_up_with_every_tool_and_never_a_token(db: PgPool) {
    let app = test_app_with(db);

    let (headers, skill) = text(&app, "/SKILL.md").await;

    let content_type = headers["content-type"].to_str().unwrap();
    assert!(content_type.starts_with("text/markdown"), "{content_type}");
    assert_eq!(headers["cache-control"], "public, max-age=3600");
    assert!(skill.starts_with("---\nname: webserver\ndescription: "));
    assert!(skill.contains("This file sets Webserver up.\n---\n"));
    assert!(skill.contains("`http://localhost/mcp`"));
    assert!(skill.contains("http://localhost/docs/ai-assistants"));
    assert!(skill.contains("needs the Pro plan"));
    assert!(skill.contains(ASK_FIRST));
    assert!(skill.contains("`get_profile`: Get your profile (reads)"));
    assert!(skill.contains("`start_checkout`: Start a checkout (changes something)"));
    for tool in tools() {
        assert!(
            skill.contains(&format!("`{}`", tool.name())),
            "{}",
            tool.name()
        );
    }
    assert!(skill.contains("`code`") && skill.contains("`detail`"));
    assert!(skill.contains("`send_feedback`"));
    assert!(skill.contains("## In the browser"));
    for task in browser_tasks() {
        let line = format!("- {}: http://localhost{}", task.what, task.path);
        assert!(skill.contains(&line), "{line}");
    }
    assert!(!skill.to_lowercase().contains("token"));
}

#[sqlx::test]
async fn the_assistant_guide_is_public_and_listed_in_llms_txt(db: PgPool) {
    let app = test_app_with(db);

    let (headers, page) = text(&app, AI_ASSISTANTS_PATH).await;
    let (_, llms) = text(&app, "/llms.txt").await;

    assert_eq!(headers["cache-control"], "public, max-age=3600");
    assert!(headers.get_all("vary").iter().any(|vary| vary == "Cookie"));
    assert!(page.contains("http://localhost/mcp"));
    assert!(page.contains("Connecting by signing in needs the Pro plan."));
    assert!(llms.contains("[Connect an AI assistant](http://localhost/docs/ai-assistants)"));
    assert!(llms.contains("(http://localhost/SKILL.md)"));
    assert!(llms.contains("`x-request-id` header (`request_id` in an MCP error)"));
}

#[sqlx::test]
async fn a_signed_in_visitor_never_gets_the_assistant_guide_from_a_cache(db: PgPool) {
    let app = App::for_tests(db);
    active_user("guide-reader@example.test", &app.db).await;
    let mut browser = Browser::new(&app, &assets(), [10, 40, 0, 1]);
    assert!(
        browser
            .sign_in("guide-reader@example.test", TEST_PASSWORD)
            .await
    );

    for path in [AI_ASSISTANTS_PATH, "/SKILL.md"] {
        let response = browser.get(path).await;

        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["cache-control"], "no-store", "{path}");
    }
}
