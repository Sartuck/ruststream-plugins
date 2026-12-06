use ruststream_sdk::host;
use std::collections::HashMap;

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

/// Return true if `url` looks like a directly playable media file/stream rather than an HTML embed page.
pub fn is_direct_media_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return false;
    }
    let path = lower.split('?').next().unwrap_or(&lower);
    let after_scheme = path.strip_prefix("https://").or_else(|| path.strip_prefix("http://")).unwrap_or(path);
    let has_file_path = after_scheme.contains('/');
    if has_file_path
        && (path.ends_with(".m3u8")
            || path.ends_with(".mp4")
            || path.ends_with(".mkv")
            || path.ends_with(".webm")
            || path.ends_with(".mp3")
            || path.ends_with(".m4a")
            || path.ends_with(".ts")
            || path.ends_with(".avi")
            || path.ends_with(".mov")
            || path.ends_with(".mpd"))
    {
        return true;
    }
    lower.contains(".m3u8?")
        || lower.contains(".mp4?")
        || lower.contains(".mkv?")
        || lower.contains(".mpd?")
        || lower.contains("pixeldrain.com/api/file/")
        || lower.contains("googlevideo.com/videoplayback")
        || lower.contains("workers.dev/")
        || lower.contains("r2.dev/")
        || lower.contains("/m3u8/")
        || lower.contains("master.txt")
}

/// Unpack Dean Edwards `eval(function(p,a,c,k,e,d){...}(...))` obfuscated JS.
pub fn unpack_js(input: &str) -> Option<String> {
    let marker = "}('";
    let start = input.find(marker)? + marker.len();
    let rest = &input[start..];
    let mut p_end = None;
    let mut escaped = false;
    for (i, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '\'' {
            p_end = Some(i);
            break;
        }
    }
    let p_end = p_end?;
    let payload = &rest[..p_end];
    let after_p = rest[p_end + 1..].trim_start_matches(',');
    let mut parts = after_p.splitn(3, ',');
    let radix: u32 = parts.next()?.trim().parse().ok()?;
    let _count: usize = parts.next()?.trim().parse().ok()?;
    let dict_raw = parts
        .next()?
        .strip_prefix('\'')?
        .split("'.split(")
        .next()?;
    let symtab: Vec<&str> = dict_raw.split('|').collect();
    let mut out = String::with_capacity(payload.len());
    let mut token = String::new();
    for ch in payload.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            token.push(ch);
        } else {
            flush_token(&mut out, &mut token, radix, &symtab);
            out.push(ch);
        }
    }
    flush_token(&mut out, &mut token, radix, &symtab);
    Some(out)
}

fn flush_token(out: &mut String, token: &mut String, radix: u32, symtab: &[&str]) {
    if token.is_empty() {
        return;
    }
    if let Ok(idx) = usize::from_str_radix(token, radix) {
        if let Some(&word) = symtab.get(idx) {
            if !word.is_empty() {
                out.push_str(word);
                token.clear();
                return;
            }
        }
    }
    out.push_str(token);
    token.clear();
}

fn push_unique(out: &mut Vec<String>, url: String) {
    if !url.is_empty() && !out.contains(&url) {
        out.push(url);
    }
}

/// Extract direct media URLs from HTML (and any packed JS inside it).
pub fn extract_media_urls_from_html(html: &str, base_url: &str) -> Vec<String> {
    let mut out = Vec::new();
    for src in select_all(html, "source[src], video[src]", Some("src"))
        .into_iter()
        .chain(select_all(html, "a[href*=\".m3u8\"], a[href*=\".mp4\"], a[href*=\".mkv\"], a[href*=\"workers.dev\"], a[href*=\"r2.dev\"], a[href*=\"pixeldrain.com/api/file\"]", Some("href")))
    {
        let u = fix_url(base_url, &src).replace(' ', "%20");
        if is_direct_media_url(&u) {
            push_unique(&mut out, u);
        }
    }

    let mut search_texts = vec![html.replace("\\/", "/")];
    let mut unpack_pos = 0;
    while let Some(rel) = html[unpack_pos..].find("eval(function(p,a,c,k,e,") {
        let start = unpack_pos + rel;
        if let Some(unpacked) = unpack_js(&html[start..]) {
            search_texts.push(unpacked.replace("\\/", "/"));
        }
        unpack_pos = start + 14;
    }
    for text in search_texts {
        for pat in ["https://", "http://"] {
            let mut pos = 0;
            while let Some(rel) = text[pos..].find(pat) {
                let start = pos + rel;
                let end = text[start..]
                    .find(|c: char| matches!(c, '"' | '\'' | '<' | '>' | ' ' | '\n' | '\r' | ')' | ']'))
                    .map(|e| start + e)
                    .unwrap_or(text.len());
                let candidate = &text[start..end];
                if is_direct_media_url(candidate) {
                    if !out.iter().any(|existing| existing.starts_with(candidate) && existing.len() > candidate.len()) {
                        push_unique(&mut out, candidate.to_string());
                    }
                } else if candidate.contains("pixeldrain.com/u/") {
                    if let Some(id) = candidate.rsplit('/').next() {
                        push_unique(&mut out, format!("https://pixeldrain.com/api/file/{id}"));
                    }
                }
                pos = end.max(start + pat.len());
            }
        }
    }
    out
}

fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='m' | 'A'..='M' => ((c as u8) + 13) as char,
            'n'..='z' | 'N'..='Z' => ((c as u8) - 13) as char,
            _ => c,
        })
        .collect()
}

/// Decode `s('o','...')` / `ck('_wp_http_N','...')` redirect pages (e.g. greenmotors/gadgetsweb) into target URLs.
pub fn decode_redirect_url(url: &str, html: &str) -> Option<String> {
    if !url.contains("id=") {
        return None;
    }
    let mut combined = String::new();
    let mut pos = 0;
    while pos < html.len() {
        let s_pos = html[pos..].find("s('o','").map(|i| pos + i);
        let ck_pos = html[pos..].find("ck('_wp_http_").map(|i| pos + i);
        match (s_pos, ck_pos) {
            (Some(s), c) if c.map_or(true, |cv| s < cv) => {
                let val_start = s + "s('o','".len();
                if let Some(end) = html[val_start..].find('\'') {
                    combined.push_str(&html[val_start..val_start + end]);
                    pos = val_start + end + 1;
                } else {
                    break;
                }
            }
            (_, Some(c)) => {
                if let Some(comma) = html[c..].find("','") {
                    let val_start = c + comma + 3;
                    if let Some(end) = html[val_start..].find('\'') {
                        combined.push_str(&html[val_start..val_start + end]);
                        pos = val_start + end + 1;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            _ => break,
        }
    }
    if combined.is_empty() {
        return None;
    }
    let d1 = host::base64_decode(&combined).ok()?;
    let d2 = host::base64_decode(&d1).ok()?;
    let r = rot13(&d2);
    let json_str = host::base64_decode(&r).ok()?;
    let val: serde_json::Value = serde_json::from_str(&json_str).ok()?;
    let o = val.get("o").and_then(|v| v.as_str()).unwrap_or_default();
    if !o.is_empty() {
        let decoded = host::base64_decode(o).ok()?;
        let trimmed = decoded.trim().to_string();
        if trimmed.starts_with("http") {
            return Some(trimmed);
        }
    }
    None
}

/// Resolve an embed or hoster page URL into directly playable media URLs (follows up to `depth` hops).
pub fn resolve_embed_to_media(url: &str, referer: &str, depth: u8) -> Vec<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.starts_with("magnet:") {
        return vec![];
    }
    if let Some(id) = trimmed.strip_prefix("https://pixeldrain.com/u/").or_else(|| trimmed.strip_prefix("http://pixeldrain.com/u/")) {
        let id = id.split('?').next().unwrap_or(id).trim_matches('/');
        return vec![format!("https://pixeldrain.com/api/file/{id}")];
    }
    if is_direct_media_url(trimmed) {
        return vec![trimmed.to_string()];
    }
    if depth == 0 {
        return vec![];
    }
    let mut headers = HashMap::new();
    if !referer.is_empty() {
        headers.insert("Referer".into(), referer.into());
    }
    headers.insert(
        "User-Agent".into(),
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".into(),
    );
    let Ok(html) = host::http_request("GET", trimmed, Some(headers), None) else {
        return vec![];
    };
    if let Some(redirected) = decode_redirect_url(trimmed, &html) {
        if depth <= 1 {
            return vec![];
        }
        return resolve_embed_to_media(&redirected, trimmed, depth - 1);
    }
    let direct = extract_media_urls_from_html(&html, trimmed);
    if !direct.is_empty() || depth <= 1 {
        return direct;
    }

    let mut candidates = Vec::new();
    for meta in select_all(&html, "meta[http-equiv]", Some("content")) {
        let lower = meta.to_ascii_lowercase();
        if let Some(idx) = lower.find("url=") {
            let target = meta[idx + 4..].trim().trim_matches(|c| c == '\'' || c == '"');
            let full = fix_url(trimmed, target);
            if full.starts_with("http") && full != trimmed {
                push_unique(&mut candidates, full);
            }
        }
    }
    for pat in [
        "window.location.href = \"",
        "window.location.href=\"",
        "window.location.href = '",
        "window.location.replace(\"",
        "window.location.replace('",
        "location.href = \"",
        "location.href=\"",
    ] {
        if let Some(target) = between(&html, pat, if pat.ends_with('\'') { "'" } else { "\"" }) {
            let full = fix_url(trimmed, target);
            if full.starts_with("http") && full != trimmed {
                push_unique(&mut candidates, full);
            }
        }
    }
    for next_url in select_all(&html, "iframe[src]", Some("src"))
        .into_iter()
        .chain(select_all(&html, "iframe[data-src]", Some("data-src")))
        .chain(select_all(&html, "a[href*=\"gamerxyt\"], a[href*=\"hubcloud\"]", Some("href")))
        .chain(select_all(&html, "a[href*=\"pixeldrain\"], a[href*=\"vcloud\"], a[href*=\"gdflix\"], a[href*=\"driveleech\"], a[href*=\"driveseed\"]", Some("href")))
        .chain(select_all(&html, "a[href*=\"hubdrive\"], a[href*=\"hblinks\"], a[href*=\"fsl\"]", Some("href")))
    {
        let full = fix_url(trimmed, &next_url);
        let lower = full.to_ascii_lowercase();
        if full == trimmed
            || full.is_empty()
            || lower.contains("login")
            || lower.contains("register")
            || lower.contains("t.me/")
            || lower.contains("bonuscaf")
            || lower.ends_with("/admin")
        {
            continue;
        }
        push_unique(&mut candidates, full);
    }

    let mut nested = Vec::new();
    for full in candidates.into_iter().take(4) {
        for media in resolve_embed_to_media(&full, trimmed, depth - 1) {
            push_unique(&mut nested, media);
        }
    }
    nested
}

/// Resolve any non-direct embed/hoster `ExtractorLink`s into directly playable media links.
pub fn resolve_links_list(
    links: Vec<ruststream_sdk::ExtractorLink>,
    default_referer: &str,
) -> Vec<ruststream_sdk::ExtractorLink> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for link in links {
        if link.url.starts_with("magnet:") {
            continue;
        }
        let ref_url = if link.referer.is_empty() {
            default_referer
        } else {
            link.referer.as_str()
        };
        let resolved = if is_direct_media_url(&link.url) {
            vec![link.url.clone()]
        } else {
            resolve_embed_to_media(&link.url, ref_url, 3)
        };
        for media in resolved {
            if seen.contains(&media) {
                continue;
            }
            seen.push(media.clone());
            let mut item = link.clone();
            item.is_m3u8 = media.contains(".m3u8");
            item.url = media;
            out.push(item);
        }
    }
    out
}

fn path_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

/// Fetch direct `.mkv`/`.mp4` links from DahmerMovies (`https://a.111477.xyz`) for a movie or episode.
pub fn dahmer_movies_links(
    kind: &str,
    title: &str,
    year: &str,
    season: u32,
    episode: u32,
) -> Vec<ruststream_sdk::ExtractorLink> {
    let mut out = Vec::new();
    let clean_year = year.trim().chars().take(4).collect::<String>();
    let dir_urls: Vec<String> = if kind == "series" {
        let mut v = vec![format!(
            "https://a.111477.xyz/tvs/{}/Season%20{season}/",
            path_encode(title)
        )];
        if clean_year.len() == 4 {
            v.insert(
                0,
                format!(
                    "https://a.111477.xyz/tvs/{}/Season%20{season}/",
                    path_encode(&format!("{title} ({clean_year})"))
                ),
            );
        }
        v
    } else {
        let mut v = Vec::new();
        if clean_year.len() == 4 {
            v.push(format!(
                "https://a.111477.xyz/movies/{}/",
                path_encode(&format!("{title} ({clean_year})"))
            ));
        }
        v.push(format!(
            "https://a.111477.xyz/movies/{}/",
            path_encode(title)
        ));
        v
    };

    let ep_tag_1 = format!("S{season:02}E{episode:02}");
    let ep_tag_2 = format!("s{season:02}e{episode:02}");

    let mut headers = HashMap::new();
    headers.insert(
        "User-Agent".into(),
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".into(),
    );
    headers.insert(
        "Accept".into(),
        "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8".into(),
    );
    headers.insert("Referer".into(), "https://a.111477.xyz/".into());

    for dir_url in dir_urls {
        let html = match host::http_request("GET", &dir_url, Some(headers.clone()), None) {
            Ok(h) => h,
            Err(e) => {
                if e.contains("429") {
                    break;
                }
                continue;
            }
        };
        for href in select_all(&html, "a[href]", Some("href")) {
            let lower = href.to_ascii_lowercase();
            if !(lower.ends_with(".mkv") || lower.ends_with(".mp4") || lower.ends_with(".avi")) {
                continue;
            }
            if kind == "series" && !href.contains(&ep_tag_1) && !lower.contains(&ep_tag_2) {
                continue;
            }
            let full = fix_url("https://a.111477.xyz", &href);
            let name = href
                .rsplit('/')
                .next()
                .unwrap_or("Direct")
                .replace("%20", " ");
            let quality = if lower.contains("2160") || lower.contains("4k") {
                2160
            } else if lower.contains("1080") {
                1080
            } else {
                720
            };
            out.push(ruststream_sdk::ExtractorLink {
                source: "DahmerMovies".into(),
                name,
                url: full,
                referer: "https://a.111477.xyz/".into(),
                quality,
                is_m3u8: false,
                ..Default::default()
            });
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}
