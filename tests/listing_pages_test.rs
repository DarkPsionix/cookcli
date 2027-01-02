//! End-to-end tests for the pages that list recipes: the front page, the whole
//! collection, the categories (top folders) and the cuisines. `cook build web`
//! writes the same pages.

#![cfg(feature = "server")]

use reqwest::StatusCode;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tempfile::TempDir;

#[path = "common/mod.rs"]
mod common;

fn write_fixture(recipes: &Path) {
    for dir in ["Mains/Pasta", "Desserts"] {
        std::fs::create_dir_all(recipes.join(dir)).unwrap();
    }
    for (file, front) in [
        ("Omelette.cook", "cuisine: French"),
        (
            "Mains/Pasta/Carbonara.cook",
            "cuisine: Italian (Rome)\nprep time: 20 min\ncook time: 45 min",
        ),
        ("Mains/Steak Frites.cook", "cuisine: french"),
        ("Desserts/Tiramisu.cook", "cuisine: Italian cuisine"),
    ] {
        std::fs::write(
            recipes.join(file),
            format!("---\n{front}\n---\nMix @flour{{200%g}}.\n"),
        )
        .unwrap();
    }
}

/// Kills the spawned server when the test ends, pass or panic.
struct ServerGuard {
    child: Child,
    port: u16,
    /// Kept so that the fixture lives as long as the server.
    dir: TempDir,
}

impl ServerGuard {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.port, path)
    }
}

impl Drop for ServerGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    listener.local_addr().expect("local addr").port()
}

/// `free_port` only reserves a port long enough to learn its number, so with
/// several tests booting servers at once another one can claim it first. The
/// server exits 1 on a bound port, so retry with a fresh one.
async fn start_server(args: &[&str]) -> ServerGuard {
    for _ in 0..5 {
        if let Some(server) = try_start_server(args).await {
            return server;
        }
    }
    panic!("could not start cook server on a free port after 5 attempts");
}

async fn try_start_server(args: &[&str]) -> Option<ServerGuard> {
    let dir = TempDir::new().expect("temp dir");
    write_fixture(&dir.path().join("recipes"));

    let port = free_port();
    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin("cook"));
    cmd.arg("server")
        .arg(dir.path().join("recipes"))
        .arg("--port")
        .arg(port.to_string())
        .args(args);
    let child = common::with_isolated_config(&mut cmd, dir.path())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn cook server");

    let mut guard = ServerGuard { child, port, dir };

    let client = reqwest::Client::new();
    let url = guard.url("/recipes");
    for _ in 0..200 {
        if guard.child.try_wait().expect("poll server").is_some() {
            // Port was taken between reserving and binding it.
            return None;
        }
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                return Some(guard);
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("cook server on port {port} never became ready");
}

async fn get(server: &ServerGuard, path: &str) -> (StatusCode, String) {
    let resp = reqwest::get(server.url(path)).await.unwrap();
    let status = resp.status();
    (status, resp.text().await.unwrap())
}

/// The `<a>` element whose `href` is `href`, up to its closing tag.
fn link<'a>(html: &'a str, href: &str) -> &'a str {
    let start = html
        .find(&format!(r#"href="{href}""#))
        .unwrap_or_else(|| panic!("no link to {href}"));
    let end = html[start..].find("</a>").expect("closing tag") + start;
    &html[start..end]
}

/// The text of every card title on a page, in page order.
fn card_titles(html: &str) -> Vec<&str> {
    html.split(r#"<h2 class="recipe-card-title">"#)
        .skip(1)
        .map(|rest| &rest[..rest.find("</h2>").unwrap()])
        .collect()
}

#[tokio::test]
async fn the_front_page_leads_into_the_collection() {
    let server = start_server(&["--site-name", "Our <Kitchen>"]).await;
    let (status, html) = get(&server, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        html.contains("<title>Our &lt;Kitchen&gt;</title>"),
        "{html}"
    );
    assert!(!html.contains("<Kitchen>"), "{html}");
    for href in [
        "/recipes",
        "/categories",
        "/cuisines",
        "/directory/Mains",
        "/directory/Desserts",
        "/cuisine/italian",
        "/cuisine/french",
    ] {
        link(&html, href);
    }
    // One recipe of the day, and the three others.
    assert_eq!(card_titles(&html).len(), 3, "{html}");
}

#[tokio::test]
async fn the_catalogue_holds_every_recipe_with_its_category() {
    let server = start_server(&[]).await;
    let (_, html) = get(&server, "/recipes").await;
    assert_eq!(
        card_titles(&html),
        ["Carbonara", "Omelette", "Steak Frites", "Tiramisu"]
    );
    let carbonara = link(&html, "/recipe/Mains/Pasta/Carbonara");
    assert!(
        carbonara.contains(r#"data-category="Mains""#),
        "{carbonara}"
    );
    assert!(carbonara.contains("Italian · Rome"), "{carbonara}");
    assert!(carbonara.contains("1 h 05"), "{carbonara}");
    assert!(html.contains(r#"class="chip" data-category="Desserts""#));
}

#[tokio::test]
async fn a_category_shows_its_folders_and_its_own_recipes() {
    let server = start_server(&[]).await;
    let (_, html) = get(&server, "/directory/Mains").await;
    assert_eq!(card_titles(&html), ["Steak Frites"]);
    link(&html, "/directory/Mains/Pasta");
    let (_, html) = get(&server, "/directory/Mains/Pasta").await;
    assert_eq!(card_titles(&html), ["Carbonara"]);
}

#[tokio::test]
async fn the_categories_are_cards_with_the_picture_of_their_folder() {
    let server = start_server(&[]).await;
    let mains = server.dir.path().join("recipes/Mains");
    std::fs::write(mains.join("Folder.png"), b"png").unwrap();
    let (_, html) = get(&server, "/categories").await;
    assert!(!html.contains("browse-nav"), "{html}");
    assert!(card_titles(&html).is_empty(), "{html}");
    link(&html, "/directory/Desserts");
    link(&html, "/directory/Mains");
    assert!(html.contains("/api/static/Mains/Folder.png"), "{html}");
    // Without a picture, the style sheet writes the name on a tint.
    assert!(html.contains(r#"data-title="Desserts"></span>"#), "{html}");
}

#[tokio::test]
async fn a_cuisine_gathers_its_spellings_and_regions() {
    let server = start_server(&[]).await;
    let (_, html) = get(&server, "/cuisine/italian").await;
    assert_eq!(card_titles(&html), ["Carbonara", "Tiramisu"]);
    let (_, html) = get(&server, "/cuisine/french").await;
    assert_eq!(card_titles(&html), ["Omelette", "Steak Frites"]);
    let (status, _) = get(&server, "/cuisine/martian").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn guests_of_a_recipes_only_server_see_the_listings() {
    let server = start_server(&["--recipes-only"]).await;
    for path in [
        "/",
        "/recipes",
        "/categories",
        "/cuisines",
        "/cuisine/french",
    ] {
        let (status, html) = get(&server, path).await;
        assert_eq!(status, StatusCode::OK, "GET {path}");
        assert!(!html.contains(r#"href="/new"#), "GET {path}");
    }
}

#[test]
fn the_static_site_has_the_same_pages() {
    let dir = TempDir::new().unwrap();
    let recipes = dir.path().join("recipes");
    write_fixture(&recipes);
    let out = dir.path().join("_site");
    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin("cook"));
    cmd.args(["build", "web"])
        .arg(&out)
        .arg("--base-path")
        .arg(&recipes)
        .args(["--site-name", "Our Kitchen"]);
    let status = common::with_isolated_config(&mut cmd, dir.path())
        .stdout(Stdio::null())
        .status()
        .expect("run cook build web");
    assert!(status.success());

    let read = |path: &str| std::fs::read_to_string(out.join(path)).unwrap();
    let home = read("index.html");
    assert!(home.contains("<title>Our Kitchen</title>"), "{home}");
    link(&home, "./recipes.html");
    link(&home, "./cuisine/italian.html");
    assert_eq!(card_titles(&read("recipes.html")).len(), 4);
    assert_eq!(card_titles(&read("cuisine/italian.html")).len(), 2);
    assert_eq!(card_titles(&read("directory/Mains.html")), ["Steak Frites"]);
    link(&read("categories.html"), "./directory/Mains.html");
    link(&read("cuisines.html"), "./cuisine/french.html");
}
