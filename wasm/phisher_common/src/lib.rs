use ruststream_sdk::host;

/// Resolve a possibly-relative URL against `base_url`.
pub fn fix_url(base_url: &str, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    if trimmed.starts_with("//") {
        return format!("https:{trimmed}");
    }
    let base = base_url.trim_end_matches('/');
    if trimmed.starts_with('/') {
        format!("{base}{trimmed}")
    } else {
        format!("{base}/{trimmed}")
    }
}

/// Percent-encode a query string for URL parameters.
pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

/// Select the first matching text or attribute from HTML via host `scraper`.
pub fn select_first(html: &str, selector: &str, attr: Option<&str>) -> Option<String> {
    host::html_select(html, selector, attr)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Select all matching texts or attributes from HTML via host `scraper`.
pub fn select_all(html: &str, selector: &str, attr: Option<&str>) -> Vec<String> {
    host::html_select(html, selector, attr).unwrap_or_default()
}

/// Extract balanced HTML element blocks `<tag ...>...</tag>` (optionally filtering by substring in opening tag).
/// Each returned slice can be queried individually with `select_first(block, ...)`.
pub fn extract_blocks<'a>(html: &'a str, tag: &str, open_contains: Option<&str>) -> Vec<&'a str> {
    let mut blocks = Vec::new();
    let lower = html.to_ascii_lowercase();
    let open_pat = format!("<{}", tag.to_ascii_lowercase());
    let close_pat = format!("</{}>", tag.to_ascii_lowercase());
    let mut pos = 0;

    while let Some(rel_start) = lower[pos..].find(&open_pat) {
        let start = pos + rel_start;
        let after_name = start + open_pat.len();
        let next_ch = lower.as_bytes().get(after_name).copied().unwrap_or(b' ');
        if !matches!(next_ch, b' ' | b'>' | b'\t' | b'\r' | b'\n' | b'/') {
            pos = after_name;
            continue;
        }
        let Some(tag_end_rel) = lower[start..].find('>') else {
            break;
        };
        let open_end = start + tag_end_rel + 1;
        if let Some(needle) = open_contains {
            if !html[start..open_end].contains(needle) {
                pos = open_end;
                continue;
            }
        }
        // Find matching closing tag accounting for nesting
        let mut depth = 1usize;
        let mut scan = open_end;
        let mut end = open_end;
        while depth > 0 && scan < lower.len() {
            let next_open = lower[scan..].find(&open_pat).map(|i| scan + i);
            let next_close = lower[scan..].find(&close_pat).map(|i| scan + i);
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    let b = lower.as_bytes().get(o + open_pat.len()).copied().unwrap_or(b' ');
                    if matches!(b, b' ' | b'>' | b'\t' | b'\r' | b'\n' | b'/') {
                        depth += 1;
                    }
                    scan = o + open_pat.len();
                }
                (_, Some(c)) => {
                    depth -= 1;
                    end = c + close_pat.len();
                    scan = end;
                }
                _ => {
                    end = html.len();
                    break;
                }
            }
        }
        blocks.push(&html[start..end]);
        pos = end;
    }
    blocks
}

/// Extract the first substring between `start` and `end`.
pub fn between<'a>(haystack: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let s_idx = haystack.find(start)? + start.len();
    let rest = &haystack[s_idx..];
    let e_idx = rest.find(end)?;
    Some(&rest[..e_idx])
}

/// Read an OpenGraph meta tag's `content` attribute.
pub fn og_meta(html: &str, property: &str) -> Option<String> {
    let css = format!("meta[property=\"{property}\"]");
    select_first(html, &css, Some("content"))
}
