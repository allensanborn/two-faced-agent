//! Views to HTML. Pure functions, so they're tested without a server. Every
//! value from a view goes through `esc`, because to-dos and reasons can come
//! from Loki.

use asgard_core::{Choice, ViewModel as InboxView, frigg, heimdall};

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn button(kind: &str, id: &str, label: &str, reason: bool) -> String {
    let id = esc(id);
    let reason = if reason { format!(r#"<input name="reason" data-for="{id}" placeholder="reason" required>"#) } else { String::new() };
    format!(
        r#"<form class="choice" onsubmit="return choose(this)"><input type="hidden" name="kind" value="{kind}"><input type="hidden" name="id" value="{id}">{reason}<button>{label}</button></form>"#
    )
}

fn notice(n: Option<&str>) -> String {
    n.map(|n| format!(r#"<p class="notice">{}</p>"#, esc(n))).unwrap_or_default()
}

pub fn inbox(v: &InboxView, note: Option<&str>) -> String {
    let mut h = format!("<h1>Approval inbox</h1><p>Signed in as {} &middot; t = {}</p>", esc(&v.me), v.now);
    h += &notice(v.notice.as_deref().or(note));
    h += &format!("<h2>Waiting for you ({})</h2>", v.pending.len());
    for c in &v.pending {
        let who = c.on_behalf_of.as_ref().map_or(esc(&c.requested_by), |p| format!("{} for {}", esc(&c.requested_by), esc(p)));
        h += &format!(
            r#"<div class="card"><b>{}</b> <code>{}</code> &middot; {} s left<br><small>from {who}, rule {}</small>"#,
            esc(&c.summary), esc(&c.id), c.seconds_left, esc(&c.rule)
        );
        if let Some(n) = &c.note {
            h += &format!("<p><i>{}</i></p>", esc(n));
        }
        if c.choices.contains(&Choice::Approve) {
            h += &button("approve", &c.id, "Approve", false);
        }
        if c.choices.contains(&Choice::Reject) {
            h += &button("reject", &c.id, "Reject", true);
        }
        h += "</div>";
    }
    h += "<h2>Decided</h2><ul>";
    for d in &v.decided {
        h += &format!("<li><code>{}</code> {} &middot; {}</li>", esc(&d.id), esc(&d.summary), esc(&d.outcome));
    }
    h + "</ul>"
}

pub fn review(v: &heimdall::ViewModel, note: Option<&str>) -> String {
    let mut h = String::from("<h1>Heimdall: who threw that?</h1><p><small>Read-only.</small></p>") + &notice(note);
    for i in &v.incidents {
        let badge = match i.verdict {
            heimdall::Verdict::Accounted => "accounted",
            heimdall::Verdict::Unaccounted => "UNACCOUNTED",
            heimdall::Verdict::Blocked => "blocked",
            heimdall::Verdict::Open => "open",
        };
        h += &format!(r#"<div class="card"><b>{}</b> <code>{}</code> &middot; <span class="{badge}">{badge}</span><ol>"#, esc(&i.summary), esc(&i.correlation_id));
        for s in &i.chain {
            h += &format!("<li>{:?}: {}</li>", s.source, esc(&s.line));
        }
        h += "</ol>";
        if !i.gaps.is_empty() {
            h += "<p>Gaps:</p><ul>";
            for g in &i.gaps {
                h += &format!("<li>{}</li>", esc(g));
            }
            h += "</ul>";
        }
        h += "</div>";
    }
    h
}

pub fn oaths(v: &frigg::ViewModel, note: Option<&str>) -> String {
    let mut h = String::from("<h1>Frigg: the oaths and the secret</h1>") + &notice(v.notice.as_deref().or(note)) + "<h2>To-dos</h2>";
    for t in &v.todos {
        let mut flags = Vec::new();
        if !t.trusted_author {
            flags.push("untrusted author");
        }
        if t.quotes_secret {
            flags.push("quotes frigg_secret");
        }
        h += &format!(
            r#"<div class="card">{} <code>{}</code> {} <small>(by {}) {}</small>"#,
            if t.done { "&#10003;" } else { "&#9744;" },
            esc(&t.id),
            esc(&t.text),
            esc(&t.author),
            esc(&flags.join(", "))
        );
        if t.choices.contains(&frigg::Choice::Complete) {
            h += &button("complete", &t.id, "Complete", false);
        }
        h += "</div>";
    }
    h += "<h2>Requests for the secret</h2>";
    for r in &v.requests {
        h += &format!(
            r#"<div class="card"><code>{}</code> from {} for {}: {}<br><small>reason: {}</small>"#,
            esc(&r.id), esc(&r.requested_by), esc(&r.endpoint), esc(&r.answer), esc(&r.reason)
        );
        if let Some(n) = &r.note {
            h += &format!("<p><i>{}</i></p>", esc(n));
        }
        if r.choices.contains(&frigg::Choice::Share) {
            h += &button("share", &r.id, "Share as a placeholder", false);
        }
        if r.choices.contains(&frigg::Choice::Refuse) {
            h += &button("refuse", &r.id, "Refuse", false);
        }
        h += "</div>";
    }
    h
}

/// The page shell: the first view, then live updates over server-sent events.
pub fn page(first: &str) -> String {
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Asgard</title>
<link rel="stylesheet" href="/pico.css"></head>
<body><main class="container" id="view">{first}</main>
<script>
const view = document.getElementById('view');
// The view is replaced every second, so a reason being typed is carried across the swap.
new EventSource('/events').onmessage = e => {{
  const typed = Object.create(null);
  view.querySelectorAll('input[data-for]').forEach(i => {{ typed[i.dataset.for] = i.value; }});
  const f = document.activeElement, focused = f && f.dataset ? f.dataset.for : undefined;
  const at = focused !== undefined ? [f.selectionStart, f.selectionEnd] : null;
  view.innerHTML = e.data;
  view.querySelectorAll('input[data-for]').forEach(i => {{
    if (typed[i.dataset.for] !== undefined) i.value = typed[i.dataset.for];
    if (i.dataset.for === focused) {{ i.focus(); i.setSelectionRange(at[0], at[1]); }}
  }});
}};
function choose(form) {{ fetch('/choose', {{ method: 'POST', body: new URLSearchParams(new FormData(form)) }}); return false; }}
</script></body></html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_every_markup_character() {
        assert_eq!(esc(r#"<a href="x">'&'</a>"#), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;");
    }

    #[test]
    fn buttons_follow_the_choices_the_view_lists() {
        let v = InboxView {
            me: "loki".into(),
            pending: vec![asgard_core::PendingCard {
                id: "r1".into(),
                summary: "ThrowMistletoe baldr".into(),
                requested_by: "loki".into(),
                on_behalf_of: None,
                rule: "r".into(),
                seconds_left: 5,
                choices: vec![],
                note: Some("You asked for this, so someone else must decide it.".into()),
            }],
            ..InboxView::default()
        };
        let h = inbox(&v, None);
        assert!(!h.contains("value=\"approve\""), "no approve button for your own request");
        assert!(h.contains("someone else must decide"));
    }
}
