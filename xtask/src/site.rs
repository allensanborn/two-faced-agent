//! cargo xtask site
//!
//! Renders the README, `docs/*.md` and every `tutorials/<slug>/index.md` into a
//! static site in `_site/`, for GitHub Pages. Tutorial front matter becomes the
//! page heading, and the iximiuz Labs directives (`::simple-task`, `::hint-box`
//! and the rest) become callouts. Links to `.md` files go to their `.html`
//! page; links to source files that are not part of the site go to GitHub.

use std::fs;
use std::path::Path;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, html};
use serde::Deserialize;

use crate::tutorial;

const OUT: &str = "_site";
const REPO: &str = "https://github.com/allensanborn/two-faced-agent";

#[derive(Deserialize)]
struct Meta {
    title: String,
    #[serde(default)]
    description: String,
}

pub fn run() -> i32 {
    match build() {
        Ok(n) => {
            println!("== {n} pages in {OUT}/. Open {OUT}/index.html");
            0
        }
        Err(e) => {
            eprintln!("site: {e}");
            1
        }
    }
}

fn build() -> Result<usize, String> {
    let _ = fs::remove_dir_all(OUT);
    let mut pages = vec!["README.md".to_string()];
    for dir in ["docs", "tutorials"] {
        let mut found: Vec<String> = fs::read_dir(dir)
            .map_err(|e| format!("{dir}: {e}"))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter_map(|p| match p.extension() {
                Some(x) if x == "md" => Some(p),
                _ if p.join("index.md").is_file() => Some(p.join("index.md")),
                _ => None,
            })
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        found.sort();
        pages.extend(found);
    }
    for src in &pages {
        let doc = fs::read_to_string(src).map_err(|e| format!("{src}: {e}"))?;
        let out = Path::new(OUT).join(html_path(src));
        fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&out, page(src, &doc)?).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    copy_dir(Path::new("docs"), &Path::new(OUT).join("docs"))?;
    Ok(pages.len())
}

/// Copies everything but markdown, so the art and the run logs the pages link to are served.
fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(from).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        let dest = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_dir(&p, &dest)?;
        } else if p.extension().is_none_or(|x| x != "md") {
            fs::copy(&p, &dest).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    Ok(())
}

pub fn html_path(md: &str) -> String {
    match md.strip_suffix("README.md") {
        Some(dir) => format!("{dir}index.html"),
        None => md.strip_suffix(".md").map_or(md.to_string(), |s| format!("{s}.html")),
    }
}

fn page(src: &str, doc: &str) -> Result<String, String> {
    let (meta, body) = match tutorial::split(doc) {
        Ok((yaml, body)) => {
            let m: Meta = serde_yaml::from_str(yaml).map_err(|e| format!("{src}: front matter: {e}"))?;
            (Some(m), body)
        }
        Err(_) => (None, doc),
    };
    let dir = Path::new(src).parent().map_or(String::new(), |p| p.to_string_lossy().into_owned());
    let root = "../".repeat(dir.matches('/').count() + usize::from(!dir.is_empty()));
    let content = render(&directives(body), &dir);
    let title = match &meta {
        Some(m) => m.title.clone(),
        None => body.lines().find_map(|l| l.strip_prefix("# ")).unwrap_or("Two-Faced Agent").to_string(),
    };
    let header = match &meta {
        Some(m) => format!("<h1>{}</h1>\n<p class=\"lede\">{}</p>\n", esc(&m.title), esc(m.description.trim())),
        None => String::new(),
    };
    Ok(format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>{CSS}</style>
</head>
<body>
<nav><a href="{root}index.html">Two-Faced Agent</a> · <a href="{REPO}">Source</a></nav>
<main>
{header}{content}</main>
<script type="module">
{LIVE}
if (document.querySelector("pre.mermaid")) {{
  const {{ default: m }} = await import("https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.esm.min.mjs");
  m.initialize({{ startOnLoad: false, theme: matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "default" }});
  await m.run({{ querySelector: "pre.mermaid" }});
}}
</script>
</body>
</html>
"#,
        title = esc(&title),
    ))
}

/// Serves a page of the site from its source, for the tutorial runner, so an edit shows on reload.
/// Only what `build` publishes is served: the README, `docs/` and the tutorials.
pub fn file(url: &str) -> Option<(&'static str, Vec<u8>)> {
    let mut path = url.split(['?', '#']).next()?.trim_start_matches('/').to_string();
    if path.split('/').any(|s| s == "..") {
        return None;
    }
    if path.is_empty() || path.ends_with('/') {
        path.push_str("index.html");
    }
    if let Some(stem) = path.strip_suffix(".html") {
        let src = if stem == "index" { "README.md".to_string() } else { format!("{stem}.md") };
        if src != "README.md" && !src.starts_with("docs/") && !src.starts_with("tutorials/") {
            return None;
        }
        let doc = fs::read_to_string(&src).ok()?;
        return Some(("text/html; charset=utf-8", page(&src, &doc).ok()?.into_bytes()));
    }
    if !path.starts_with("docs/") || path.ends_with(".md") {
        return None;
    }
    let kind = match path.rsplit('.').next() {
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("txt" | "log") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    Some((kind, fs::read(&path).ok()?))
}

/// Turns the iximiuz Labs `::name ... ::` blocks into HTML that markdown renders inside.
fn directives(body: &str) -> String {
    let mut out = String::new();
    let mut lines = body.lines();
    let mut fence = false;
    while let Some(line) = lines.next() {
        let t = line.trim();
        if t.starts_with("```") {
            fence = !fence;
        }
        let Some(kind) = t.strip_prefix("::").filter(|k| !fence && !k.is_empty() && !k.contains(' ')) else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let block: Vec<&str> = lines.by_ref().take_while(|l| l.trim() != "::").collect();
        let (head, rest) = match block.iter().skip(1).position(|l| l.trim() == "---") {
            Some(i) if block.first().is_some_and(|l| l.trim() == "---") => (&block[1..=i], &block[i + 2..]),
            _ => (&block[..0], &block[..]),
        };
        let attr = |key: &str| {
            head.iter()
                .find_map(|l| l.trim().trim_start_matches(':').strip_prefix(key)?.strip_prefix(':'))
                .map_or(String::new(), |v| v.trim().to_string())
        };
        let text = rest.join("\n");
        out.push_str(&match kind {
            "simple-task" | "user-input-task" => {
                let card = tutorial::cards(&format!("::{kind}\n{}\n::\n", block.join("\n"))).remove(0);
                let label = if card.input { "Question" } else { "Task" };
                format!(
                    // A question's "when it passes" text is its answer, so it shows only once the task is done.
                    "<div class=\"task\" data-task=\"{}\"{}>\n\n**{label}:** {}\n\n<div class=\"passed\">\n\n*When it passes:* {}\n\n</div>\n\n<p class=\"status\"></p></div>\n",
                    esc(&card.name),
                    if card.input { " data-input" } else { "" },
                    card.active.trim_end_matches("..."),
                    card.completed
                )
            }
            "hint-box" | "details-box" => {
                format!("<details class=\"{kind}\"><summary>{}</summary>\n\n{text}\n\n</details>\n", esc(&attr("summary")))
            }
            _ => format!("<div class=\"remark {}\">\n\n{text}\n\n</div>\n", esc(&attr("kind"))),
        });
    }
    out
}

fn render(md: &str, dir: &str) -> String {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_FOOTNOTES;
    let mut events: Vec<Event> = Parser::new_ext(md, opts).collect();
    // GitHub's heading ids, so `page.md#some-heading` links keep working.
    for i in 0..events.len() {
        if let Event::Start(Tag::Heading { .. }) = events[i] {
            let mut text = String::new();
            for e in &events[i + 1..] {
                match e {
                    Event::End(TagEnd::Heading(_)) => break,
                    Event::Text(t) | Event::Code(t) => text.push_str(t),
                    _ => {}
                }
            }
            if let Event::Start(Tag::Heading { id, .. }) = &mut events[i] {
                *id = Some(CowStr::from(slug(&text)));
            }
        }
    }
    let mut mermaid = false;
    let events = events.into_iter().map(|e| match e {
        Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
            Event::Start(Tag::Link { link_type, dest_url: link(dir, &dest_url).into(), title, id })
        }
        Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(lang))) if &*lang == "mermaid" => {
            mermaid = true;
            Event::Html("<pre class=\"mermaid\">".into())
        }
        Event::End(TagEnd::CodeBlock) if mermaid => {
            mermaid = false;
            Event::Html("</pre>\n".into())
        }
        e => e,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

pub fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// Rewrites a link found in a page under `dir` for the site.
fn link(dir: &str, url: &str) -> String {
    if url.contains("://") || url.starts_with('#') || url.starts_with("mailto:") {
        return url.to_string();
    }
    let (path, anchor) = url.split_once('#').map_or((url, String::new()), |(p, a)| (p, format!("#{a}")));
    if path.ends_with(".md") {
        return format!("{}{anchor}", html_path(path));
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let resolved = parts.join("/");
    if resolved.starts_with("docs/") {
        url.to_string()
    } else {
        format!("{REPO}/blob/main/{resolved}{anchor}")
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// On the runner's server, `/tasks` answers and each task card shows its live state; on GitHub Pages it 404s and nothing changes.
const LIVE: &str = r#"
const LABEL = { waiting: "Not started yet.", active: "Your turn: the check runs every second.", answer: "Your answer:", done: "✓ Done.", failed: "✗ This check failed. Its message is in the terminal that runs the checks." };
async function tick() {
  let r;
  try { r = await fetch("/tasks", { cache: "no-store" }); } catch { return; }
  if (!r.ok) return;
  const { tasks, view } = await r.json();
  for (const el of document.querySelectorAll(".task[data-task]")) {
    const t = tasks[el.dataset.task];
    if (!t) continue;
    el.dataset.state = t.state;
    el.querySelector(".status").textContent = LABEL[t.state] + (t.hint ? " Hint: " + t.hint : "");
    let form = el.querySelector("form");
    if (t.state === "answer" && "input" in el.dataset && !form) {
      el.insertAdjacentHTML("beforeend", '<form><input aria-label="Your answer" autocomplete="off"> <button>Submit</button></form>');
      form = el.querySelector("form");
      form.addEventListener("submit", async e => {
        e.preventDefault();
        const value = form.querySelector("input").value;
        const ok = await fetch("/answer", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ task: el.dataset.task, value }) }).then(r => r.ok, () => false);
        if (!ok) el.querySelector(".status").textContent = "The checks are not waiting for this answer. Is the terminal that runs them still open?";
      });
    }
    if (form && t.state !== "answer") form.remove();
  }
  if (view && !document.getElementById("live")) document.querySelector("nav").insertAdjacentHTML("beforeend", ' · <a id="live" href="/" target="_blank">Live view of the services</a>');
  setTimeout(tick, 1000);
}
if (document.querySelector(".task[data-task]")) tick();
"#;

const CSS: &str = r#"
:root { color-scheme: light dark; --fg: #1f2328; --bg: #fff; --muted: #59636e; --line: #d1d9e0; --code: #f6f8fa; --accent: #0969da; --task: #dafbe1; --remark: #ddf4ff; }
@media (prefers-color-scheme: dark) { :root { --fg: #e6edf3; --bg: #0d1117; --muted: #9198a1; --line: #3d444d; --code: #151b23; --accent: #4493f8; --task: #12261e; --remark: #0c2d4b; } }
body { margin: 0; color: var(--fg); background: var(--bg); font: 16px/1.6 system-ui, -apple-system, "Segoe UI", sans-serif; }
nav { padding: .75rem 1.5rem; border-bottom: 1px solid var(--line); font-weight: 600; }
main { max-width: 52rem; margin: 0 auto; padding: 1.5rem; }
a { color: var(--accent); }
h1, h2, h3 { line-height: 1.25; } h2 { border-bottom: 1px solid var(--line); padding-bottom: .3rem; margin-top: 2.5rem; }
.lede { color: var(--muted); font-size: 1.1rem; }
code { background: var(--code); padding: .1em .35em; border-radius: 4px; font-size: .9em; }
pre { background: var(--code); padding: 1rem; overflow-x: auto; border-radius: 6px; line-height: 1.45; }
pre code { background: none; padding: 0; }
pre.mermaid { background: none; text-align: center; }
table { border-collapse: collapse; display: block; overflow-x: auto; margin: 1rem 0; }
th, td { border: 1px solid var(--line); padding: .4rem .75rem; vertical-align: top; }
img { max-width: 100%; height: auto; image-rendering: pixelated; }
blockquote { margin: 0; padding: 0 1rem; color: var(--muted); border-left: .25rem solid var(--line); }
.task, .remark { border-left: 4px solid var(--accent); background: var(--remark); padding: .1rem 1rem; margin: 1rem 0; border-radius: 0 6px 6px 0; }
.task { border-color: #1a7f37; background: var(--task); }
details { border: 1px solid var(--line); border-radius: 6px; padding: .5rem 1rem; margin: 1rem 0; }
summary { cursor: pointer; font-weight: 600; }
.status { font-weight: 600; } .status:empty { display: none; }
.task[data-input]:not([data-state=done]) .passed { display: none; }
.task form { margin: 0 0 1rem; } .task input { font: inherit; padding: .3rem .5rem; min-width: 16rem; } .task button { font: inherit; padding: .3rem .8rem; }
.task[data-state=waiting] { border-color: var(--line); background: var(--code); }
.task[data-state=active], .task[data-state=answer] { border-color: #bf8700; background: var(--remark); }
.task[data-state=failed] { border-color: #cf222e; }
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directives_become_callouts() {
        let md = "a\n\n::hint-box\n---\n:summary: Hint 1\n---\nUse `has`.\n::\n\n::remark-box\n---\nkind: info\n---\nNote.\n::\n\n::user-input-task\n---\n:tasks: tasks\n:name: v\n---\n#active\nWhich policy?\n#completed\nRight.\n::\n\n```\n::not-a-directive\n```\n";
        let out = directives(md);
        assert!(out.contains("<details class=\"hint-box\"><summary>Hint 1</summary>\n\nUse `has`.\n\n</details>"), "{out}");
        assert!(out.contains("<div class=\"remark info\">\n\nNote.\n\n</div>"), "{out}");
        assert!(out.contains("<div class=\"task\" data-task=\"v\" data-input>\n\n**Question:** Which policy?\n\n<div class=\"passed\">\n\n*When it passes:* Right."), "{out}");
        assert!(out.contains("```\n::not-a-directive\n```"), "{out}");
    }

    #[test]
    fn serves_only_the_published_site() {
        // Tests run in xtask/; the server runs from the repository root.
        std::env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/..")).unwrap();
        let (kind, page) = file("/tutorials/0-an-agent-with-no-wall/index.html").unwrap();
        assert_eq!(kind, "text/html; charset=utf-8");
        assert!(String::from_utf8(page).unwrap().contains("data-task=\"verify_board_running\""));
        assert!(file("/").is_some(), "the README");
        assert!(file("/docs/art/loki.svg").is_some());
        assert!(file("/docs/../Cargo.toml").is_none());
        assert!(file("/docs/cast.md").is_none(), "markdown is served as its page");
        assert!(file("/xtask/src/main.html").is_none());
    }

    #[test]
    fn links_go_to_pages_or_github() {
        assert_eq!(link("docs", "../README.md"), "../index.html");
        assert_eq!(link("", "docs/reference.md#run-chapter-3"), "docs/reference.html#run-chapter-3");
        assert_eq!(link("docs", "lab1-run.txt"), "lab1-run.txt");
        assert_eq!(link("docs", "../crates/asgard-core"), format!("{REPO}/blob/main/crates/asgard-core"));
        assert_eq!(link("", "https://x.org/a.md"), "https://x.org/a.md");
        assert_eq!(slug("Run Chapter 3"), "run-chapter-3");
        assert_eq!(slug("Chapter 1: the mistletoe proof"), "chapter-1-the-mistletoe-proof");
    }
}
