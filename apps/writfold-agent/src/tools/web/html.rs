//! A page's text and links (#677), from bytes of any media type. Bounded and
//! tolerant: a tag is dropped, `script` and `style` are dropped with what is
//! inside, a few entities are decoded, blank space is collapsed, and each
//! `href` is made an absolute `http` or `https` URL through the fetch
//! crate's own joiner (anything else is left out). Tested, not proved.
use writfold_fetch::url;

/// Links listed after a page's text, at most.
const MAX_LINKS: usize = 50;

fn entity(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// The value of `name` in a tag's attributes.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let at = lower.find(&format!("{name}="))? + name.len() + 1;
    let rest = &tag[at..];
    let (quote, body) = match rest.chars().next()? {
        q @ ('"' | '\'') => (Some(q), &rest[1..]),
        _ => (None, rest),
    };
    let end = match quote {
        Some(q) => body.find(q)?,
        None => body
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(body.len()),
    };
    Some(entity(&body[..end]))
}

/// A `mailto:`, `javascript:`, `tel:` and the like: not a page to fetch.
fn has_other_scheme(href: &str) -> bool {
    let href = href.trim();
    match href.split_once(':') {
        Some((scheme, _)) if !scheme.is_empty() && !scheme.contains(['/', '?', '#']) => {
            !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        }
        _ => false,
    }
}

/// The text of `html`, one blank-collapsed line per block, and its links.
pub fn reduce(html: &str, base: &str) -> (String, Vec<String>) {
    let mut text = String::new();
    let mut links: Vec<String> = Vec::new();
    let mut skipping: Option<&str> = None;
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        if skipping.is_none() {
            text.push_str(&entity(&rest[..open]));
        }
        let after = &rest[open + 1..];
        let Some(close) = after.find('>') else {
            rest = "";
            break;
        };
        let tag = &after[..close];
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match (skipping, tag.starts_with('/')) {
            (Some(inside), true) if inside == name => skipping = None,
            (Some(_), _) => {}
            (None, false) if name == "script" || name == "style" => {
                skipping = Some(if name == "script" { "script" } else { "style" });
            }
            (None, false) if name == "a" => {
                if let Some(href) = attribute(tag, "href").filter(|h| !has_other_scheme(h))
                    && let Ok(absolute) = url::join(base, &href)
                    && !links.contains(&absolute)
                    && links.len() < MAX_LINKS
                {
                    links.push(absolute);
                }
            }
            _ => {}
        }
        if matches!(
            name.as_str(),
            "p" | "br" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre"
        ) {
            text.push('\n');
        }
        rest = &after[close + 1..];
    }
    if skipping.is_none() {
        text.push_str(&entity(rest));
    }
    (collapse(&text), links)
}

fn collapse(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() && out.last().is_none_or(String::is_empty) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::reduce;

    #[test]
    fn text_and_absolute_links_come_out_and_scripts_stay_out() {
        let html = "<html><head><style>p{x}</style><script>alert(1)</script></head>\
            <body><h1>Title &amp; more</h1><p>One <a href=\"/a/b?x=1\">link</a> two</p>\
            <a href='https://other.org/z#f'>o</a> <a href=\"mailto:x@y\">m</a> \
            <a href=\"../up\">u</a> <a href=\"/a/b?x=1\">dup</a></body></html>";
        let (text, links) = reduce(html, "https://example.org/dir/page");
        assert_eq!(text, "Title & more\n\nOne link two\no m u dup");
        assert_eq!(
            links,
            [
                "https://example.org/a/b?x=1",
                "https://other.org/z",
                "https://example.org/up"
            ]
        );
    }

    #[test]
    fn broken_markup_and_many_links_are_bounded() {
        let (text, links) = reduce("a <b unclosed", "https://example.org/");
        assert_eq!((text.as_str(), links.len()), ("a", 0));
        let many: String = (0..80)
            .map(|n| format!("<a href=\"/p{n}\">x</a>"))
            .collect();
        assert_eq!(reduce(&many, "https://example.org/").1.len(), 50);
    }
}
