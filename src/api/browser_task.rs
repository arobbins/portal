use std::sync::OnceLock;

use crate::permission::Permission;
use crate::site::SITE_NAME;

pub struct BrowserTask {
    pub what: &'static str,
    pub path: String,
}

type TaskFor = fn(Permission) -> Option<BrowserTask>;

static TASK_FOR: OnceLock<TaskFor> = OnceLock::new();

pub fn register_browser_tasks(task_for: TaskFor) {
    TASK_FOR.get_or_init(|| task_for);
}

#[expect(
    clippy::panic,
    reason = "a server that never registered its browser tasks must not start"
)]
pub fn browser_task(permission: Permission) -> Option<BrowserTask> {
    #[cfg(test)]
    crate::server::tools::register();
    match TASK_FOR.get() {
        Some(task_for) => task_for(permission),
        None => panic!("the browser tasks are registered at startup"),
    }
}

pub fn browser_tasks() -> Vec<BrowserTask> {
    Permission::ALL
        .into_iter()
        .filter_map(browser_task)
        .collect()
}

pub fn in_the_browser(url: impl Fn(&str) -> String) -> String {
    let lines: Vec<String> = browser_tasks()
        .iter()
        .map(|task| format!("- {}: {}", task.what, url(&task.path)))
        .collect();
    format!(
        "Only the person can do these, signed in to {SITE_NAME} in their browser. When they ask for one, give them its link:\n\n{}",
        lines.join("\n")
    )
}
