//! Reads links and heading anchors out of Markdown, the way GitHub shows it.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Default)]
pub struct Page {
    /// Link target and line number.
    pub links: Vec<(String, usize)>,
    pub anchors: HashSet<String>,
}

pub fn parse(source: &str) -> Page {
    let mut page = Page::default();
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut fence: Option<(char, usize)> = None;
    let mut in_comment = false;
    let mut previous = String::new();

    for (index, raw) in source.lines().enumerate() {
        let trimmed = raw.trim_start();
        let marker = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'));
        let length = marker.map_or(0, |m| trimmed.chars().take_while(|c| *c == m).count());
        if let Some((open, size)) = fence {
            if marker == Some(open) && length >= size && trimmed[length..].trim().is_empty() {
                fence = None;
            }
            continue;
        }
        if let Some(marker) = marker.filter(|_| length >= 3) {
            // An inline span such as ```a``` is not a fence.
            if marker == '~' || !trimmed[length..].contains('`') {
                fence = Some((marker, length));
                previous.clear();
                continue;
            }
        }

        let line = remove_comments(raw, &mut in_comment);
        let trimmed = line.trim();
        let level = trimmed.chars().take_while(|c| *c == '#').count();
        let after = &trimmed[level..];
        let underline =
            !trimmed.is_empty() && (trimmed.chars().all(|c| c == '=') || trimmed.chars().all(|c| c == '-'));
        if (1..=6).contains(&level) && (after.is_empty() || after.starts_with([' ', '\t'])) {
            let text = after.trim();
            let without = text.trim_end_matches('#');
            let text = if without.is_empty() || without.ends_with(' ') { without } else { text };
            add_heading(text, &mut used, &mut page.anchors);
            previous.clear();
        } else if underline && !previous.is_empty() {
            add_heading(&previous, &mut used, &mut page.anchors);
            previous.clear();
        } else {
            previous = trimmed.to_string();
        }

        let text = blank_code(&line);
        find_links(&text, index + 1, &mut page.links);
        for name in ["id", "name"] {
            for value in attributes(&text, name) {
                page.anchors.insert(value.to_lowercase());
            }
        }
    }
    page
}

fn remove_comments(line: &str, inside: &mut bool) -> String {
    let mut out = String::new();
    let mut rest = line;
    loop {
        if *inside {
            let Some(end) = rest.find("-->") else { return out };
            rest = &rest[end + 3..];
            *inside = false;
        }
        let Some(start) = rest.find("<!--") else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..start]);
        rest = &rest[start + 4..];
        *inside = true;
    }
}

/// Replaces `code` with spaces, because links inside it are only examples.
fn blank_code(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let ticks = rest[open..].chars().take_while(|c| *c == '`').count();
        let fence = &rest[open..open + ticks];
        out.push_str(&rest[..open]);
        let body = &rest[open + ticks..];
        match body.find(fence) {
            Some(close) => {
                out.push(' ');
                rest = &body[close + ticks..];
            }
            None => {
                out.push_str(fence);
                rest = body;
            }
        }
    }
    out.push_str(rest);
    out
}

fn find_links(line: &str, number: usize, links: &mut Vec<(String, usize)>) {
    // [text](target "title") and ![alt](target)
    for (at, _) in line.match_indices("](") {
        if let Some(target) = target(&line[at + 2..]) {
            links.push((target, number));
        }
    }
    // [name]: target
    let trimmed = line.trim_start();
    if trimmed.starts_with('[') && !trimmed.starts_with("[^") {
        if let Some((_, rest)) = trimmed.split_once("]:") {
            let first = rest.split_whitespace().next().unwrap_or("");
            let first = first.trim_start_matches('<').trim_end_matches('>');
            if !first.is_empty() && !trimmed[..trimmed.len() - rest.len() - 2].contains(']') {
                links.push((first.to_string(), number));
            }
        }
    }
    for name in ["href", "src"] {
        links.extend(attributes(line, name).into_iter().map(|value| (value, number)));
    }
}

fn target(text: &str) -> Option<String> {
    let text = text.trim_start();
    if let Some(rest) = text.strip_prefix('<') {
        return rest.split_once('>').map(|(target, _)| target.to_string()).filter(|t| !t.is_empty());
    }
    let mut depth = 0;
    for (at, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return (at > 0).then(|| text[..at].to_string()),
            ')' => depth -= 1,
            // A title may follow, but the bracket still has to close.
            c if c.is_whitespace() => {
                return (at > 0 && text[at..].contains(')')).then(|| text[..at].to_string());
            }
            _ => {}
        }
    }
    None
}

/// Values of an HTML attribute, such as every `src="..."` on the line.
fn attributes(line: &str, name: &str) -> Vec<String> {
    let mut values = Vec::new();
    for quote in ['"', '\''] {
        let pattern = format!(" {name}={quote}");
        for (at, _) in line.match_indices(&pattern) {
            // Must be inside a tag.
            let inside = line[..at].rfind('<') > line[..at].rfind('>')
                || (line[..at].contains('<') && !line[..at].contains('>'));
            let rest = &line[at + pattern.len()..];
            if let Some((value, _)) = rest.split_once(quote).filter(|(value, _)| inside && !value.is_empty())
            {
                values.push(value.to_string());
            }
        }
    }
    values
}

fn add_heading(text: &str, used: &mut HashMap<String, usize>, anchors: &mut HashSet<String>) {
    let slug = slug(text);
    let count = used.entry(slug.clone()).or_insert(0);
    // GitHub numbers repeated headings: usage, usage-1, usage-2.
    anchors.insert(if *count == 0 { slug } else { format!("{slug}-{count}") });
    *count += 1;
}

fn slug(heading: &str) -> String {
    plain(heading)
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') || is_mark(*c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Accents and vowel signs that are stored as separate characters.
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x0900..=0x0DFF | 0x0E31..=0x0E4E)
}

/// Heading text as shown: `[text](url)` becomes `text`, and HTML tags go.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '<' {
            if let Some(end) = rest.find('>') {
                rest = &rest[end + 1..];
                continue;
            }
        }
        if rest.starts_with("![") {
            // Images add no text.
            if let Some(end) = rest.find("](").and_then(|at| rest[at..].find(')').map(|end| at + end)) {
                rest = &rest[end + 1..];
                continue;
            }
        }
        if rest.starts_with("](") {
            if let Some(end) = rest.find(')') {
                rest = &rest[end + 1..];
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

pub fn is_external(target: &str) -> bool {
    if target.starts_with("//") {
        return true;
    }
    let scheme = target.split([':', '/', '#', '?']).next().unwrap_or("");
    target[scheme.len()..].starts_with(':')
        && scheme.len() > 1
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        // Template placeholders such as {{ url }} are filled in later.
        || target.contains("{{")
}

/// Turns `%20` into a space.
pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| bytes.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(source: &str) -> Vec<String> {
        parse(source).links.into_iter().map(|(target, _)| target).collect()
    }

    #[test]
    fn finds_links() {
        assert_eq!(links("[a](b.md) ![c](d.png \"title\")"), ["b.md", "d.png"]);
        assert_eq!(links("[a](<my file.md>) [b](c_(d).md)"), ["my file.md", "c_(d).md"]);
        assert_eq!(links("[ref]: docs/a.md 'title'"), ["docs/a.md"]);
        assert_eq!(links("<p><img width=\"5\" src=\"a.png\"></p>"), ["a.png"]);
        assert_eq!(links("[![badge](b.svg)](LICENSE)"), ["b.svg", "LICENSE"]);
    }

    #[test]
    fn ignores_code_and_comments() {
        assert!(links("```\n[a](b)\n```\n~~~md\n[a](b)\n```\n~~~").is_empty());
        assert!(links("Use `[a](b)` and ``[c](`d`)``").is_empty());
        assert!(links("<!-- [a](b)\n[c](d) -->").is_empty());
        assert!(links("[^1]: a footnote").is_empty());
    }

    #[test]
    fn builds_the_same_anchors_as_github() {
        for (heading, anchor) in [
            ("Getting Started", "getting-started"),
            ("What's new?", "whats-new"),
            ("`git grump` & friends", "git-grump--friends"),
            ("[Link](https://x.y) text", "link-text"),
            ("snake_case v1.2", "snake_case-v12"),
            ("Déjà vu 日本語", "déjà-vu-日本語"),
            ("🚀 Launch", "-launch"),
        ] {
            assert_eq!(slug(heading), anchor, "{heading}");
        }
    }

    #[test]
    fn finds_every_heading_style() {
        let page =
            parse("# One #\n\nTwo\n===\n\n## One\n\n<a id=\"Three\"></a>\n\n#hashtag\n\n```\n# four\n```");
        let mut anchors: Vec<_> = page.anchors.into_iter().collect();
        anchors.sort();
        assert_eq!(anchors, ["one", "one-1", "three", "two"]);
    }

    #[test]
    fn knows_what_is_external() {
        for target in ["https://a.b", "mailto:a@b.c", "//cdn.x/y", "{{ url }}"] {
            assert!(is_external(target), "{target}");
        }
        for target in ["a.md", "#top", "docs/a.md#x:y", "/a"] {
            assert!(!is_external(target), "{target}");
        }
    }

    #[test]
    fn decodes_percent_codes() {
        assert_eq!(decode("my%20file%C3%A9.md"), "my fileé.md");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz%é"), "%zz%é");
    }
}
