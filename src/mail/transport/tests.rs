use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize};

use super::*;
use crate::secret::random_base62;

fn mail_dir() -> PathBuf {
    std::env::temp_dir().join(format!("transport-mail-{}", random_base62(12)))
}

fn email(body: String) -> Email {
    Email {
        to: "reader@example.test".into(),
        subject: "Hello".into(),
        text: body.clone(),
        html: body,
        headers: BTreeMap::new(),
    }
}

fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[tokio::test]
async fn a_sent_email_leaves_only_its_json_file() {
    let dir = mail_dir();
    let mailer = Mailer::File { dir: dir.clone() };

    mailer.send(&email("Hi".into())).await.unwrap();

    let names = names(&dir);
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].ends_with(".json") && !names[0].starts_with('.'));
    let sent: Email = serde_json::from_slice(&std::fs::read(dir.join(&names[0])).unwrap()).unwrap();
    assert_eq!(sent.subject, "Hello");
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn a_reader_polling_the_folder_never_sees_half_a_file() {
    let dir = mail_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let mailer = Mailer::File { dir: dir.clone() };
    let done = Arc::new(AtomicBool::new(false));
    let broken = Arc::new(AtomicUsize::new(0));
    let reader = {
        let (dir, done, broken) = (dir.clone(), done.clone(), broken.clone());
        std::thread::spawn(move || {
            let mut seen = std::collections::BTreeSet::new();
            while !done.load(Ordering::Relaxed) {
                for name in names(&dir) {
                    if !name.ends_with(".json") || !seen.insert(name.clone()) {
                        continue;
                    }
                    let bytes = std::fs::read(dir.join(&name)).unwrap_or_default();
                    if serde_json::from_slice::<Email>(&bytes).is_err() {
                        broken.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        })
    };

    for _ in 0..40 {
        mailer.send(&email("x".repeat(1024 * 1024))).await.unwrap();
    }
    done.store(true, Ordering::Relaxed);
    reader.join().unwrap();

    assert_eq!(broken.load(Ordering::Relaxed), 0);
    std::fs::remove_dir_all(dir).unwrap();
}
