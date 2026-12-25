use ruststream_sdk::host;
use std::collections::HashMap;

mod details;
pub use details::{add_dubs, apply_cinemeta, stremio_links, unix_ms, with_details};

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
        let host_start = base.find("://").map_or(0, |i| i + 3);
        let origin_end = base[host_start..].find(['/', '?', '#']).map_or(base.len(), |i| host_start + i);
        format!("{}{trimmed}", &base[..origin_end])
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

#[cfg(not(test))]
use host::html_select;
#[cfg(test)]
use tests::html_select;

/// Select the first matching text or attribute from HTML via host `scraper`.
/// `.` means the outermost element of `html` itself.
pub fn select_first(html: &str, selector: &str, attr: Option<&str>) -> Option<String> {
    let selector = if selector == "." { "body > *" } else { selector };
    html_select(html, selector, attr)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Select all matching texts or attributes from HTML via host `scraper`.
pub fn select_all(html: &str, selector: &str, attr: Option<&str>) -> Vec<String> {
    html_select(html, selector, attr).unwrap_or_default()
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
    // Decoy clip VOE shows to scripts, mirror and share pages, and `{id}` templates in player scripts.
    if ["test-videos.co.uk", "multiup", "fxcloud.", "{"].iter().any(|bad| lower.contains(bad)) {
        return false;
    }
    let path = lower.split('?').next().unwrap_or(&lower);
    let after_scheme = path.strip_prefix("https://").or_else(|| path.strip_prefix("http://")).unwrap_or(path);
    let has_file_path = after_scheme.contains('/');
    if [".gif", ".jpg", ".png", ".webp", ".js", ".css", ".zip"].iter().any(|ext| path.ends_with(ext)) {
        return false;
    }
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
        || lower.contains("video-downloads.googleusercontent.com/")
        || lower.contains("workers.dev/")
        || lower.contains("r2.dev/")
        || lower.contains("r2.cloudflarestorage.com/")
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

/// Packer digits are `0-9a-zA-Z` (base 62), beyond the base 36 limit of `from_str_radix`.
fn parse_packed_index(token: &str, radix: u32) -> Option<usize> {
    token.bytes().try_fold(0usize, |acc, b| {
        let digit = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'z' => b - b'a' + 10,
            b'A'..=b'Z' => b - b'A' + 36,
            _ => return None,
        } as u32;
        if digit >= radix {
            return None;
        }
        acc.checked_mul(radix as usize)?.checked_add(digit as usize)
    })
}

fn flush_token(out: &mut String, token: &mut String, radix: u32, symtab: &[&str]) {
    if token.is_empty() {
        return;
    }
    if let Some(idx) = parse_packed_index(token, radix) {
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
/// File address of a Pixeldrain share page (`pixeldrain.com/u/<id>`, also on its other domains).
fn pixeldrain_file(url: &str) -> Option<String> {
    let (host, id) = url.split_once("/u/")?;
    // `negn6f` is a removed how-to clip HubCloud puts on every file page.
    let id = id.split(['?', '#', '/']).next().filter(|id| !id.is_empty() && *id != "negn6f")?;
    host.contains("://pixeldrain.").then(|| format!("https://pixeldrain.com/api/file/{id}"))
}

/// Undo the JSON and HTML escaping of addresses inside scripts and attributes.
fn unescape_urls(text: &str) -> String {
    text.replace("\\/", "/")
        .replace(":////", "://")
        .replace("\\\\u0026", "&")
        .replace("\\u0026", "&")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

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

    let mut search_texts = vec![unescape_urls(html)];
    let mut unpack_pos = 0;
    while let Some(rel) = html[unpack_pos..].find("eval(function(p,a,c,k,e,") {
        let start = unpack_pos + rel;
        if let Some(unpacked) = unpack_js(&html[start..]) {
            search_texts.push(unescape_urls(&unpacked));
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
                // e.g. fastdl's `dl.php?link=https://...`, which only wraps the file address
                let candidate = candidate.split_once("?link=").map_or(candidate, |(_, inner)| inner);
                if is_direct_media_url(candidate) {
                    if !out.iter().any(|existing| existing.starts_with(candidate) && existing.len() > candidate.len()) {
                        push_unique(&mut out, candidate.to_string());
                    }
                } else if let Some(file) = pixeldrain_file(candidate) {
                    push_unique(&mut out, file);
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
/// HLS address in the public metadata of a Dailymotion video.
fn dailymotion_streams(metadata: &str) -> Vec<String> {
    let val: serde_json::Value = serde_json::from_str(metadata).unwrap_or_default();
    val["qualities"]["auto"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|q| q["url"].as_str().map(str::to_string))
        .collect()
}

/// Server buttons of the form `showVideo('<base64 of the embed address>', ..)`.
fn show_video_urls(html: &str) -> Vec<String> {
    html.split("showVideo('")
        .skip(1)
        .filter_map(|rest| host::base64_decode(rest.split('\'').next()?).ok())
        .filter(|url| url.starts_with("http"))
        .collect()
}

/// True for links to a hoster's own home, "about" or policy pages, which never lead to a file.
fn is_site_link(page: &str, link: &str) -> bool {
    let path = link.split_once("://").and_then(|(_, rest)| rest.split_once('/')).map_or("", |(_, p)| p);
    path.is_empty() || (host_label(page) == host_label(link) && !link.contains("hubcloud.php"))
}

/// Search results of the sites that answer with Typesense hits (`post_title`, `permalink`, `post_thumbnail`).
pub fn typesense_cards(body: &str, base_url: &str, name: &str) -> Vec<ruststream_sdk::SearchResponse> {
    let val: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    val["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|hit| {
            let doc = hit.get("document").unwrap_or(hit);
            let title = doc["post_title"].as_str()?.to_string();
            let url = fix_url(base_url, doc["permalink"].as_str()?);
            Some(ruststream_sdk::SearchResponse {
                tv_type: detect_tv_type(&title, &url, "Movie"),
                year: extract_year(&title),
                quality: extract_quality(&title),
                poster_url: doc["post_thumbnail"].as_str().map(|p| fix_url(base_url, p)),
                name: title,
                url,
                api_name: name.into(),
            })
        })
        .collect()
}

pub fn resolve_embed_to_media(url: &str, referer: &str, depth: u8) -> Vec<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.starts_with("magnet:") {
        return vec![];
    }
    if let Some(file) = pixeldrain_file(trimmed) {
        return vec![file];
    }
    if is_direct_media_url(trimmed) {
        return vec![trimmed.to_string()];
    }
    if trimmed.contains("://pixeldrain.") {
        return vec![];
    }
    if let Some(id) = trimmed.strip_prefix("https://player.zilla-networks.com/play/") {
        return vec![format!("https://player.zilla-networks.com/m3u8/{id}")];
    }
    if let Some((_, id)) = trimmed
        .split_once("dailymotion.com/")
        .and_then(|(_, rest)| rest.split_once("video/").or_else(|| rest.split_once("video=")))
    {
        let id = id.split(['?', '&', '/']).next().unwrap_or(id);
        let api = format!("https://www.dailymotion.com/player/metadata/video/{id}");
        return host::http_get(&api).map(|body| dailymotion_streams(&body)).unwrap_or_default();
    }
    // Closed for good; their old embeds only cost a connection timeout each.
    if depth == 0 || ["openload.", "streamango.", "verystream.", "uptostream."].iter().any(|h| trimmed.contains(h)) {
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
        "var url = '",
        "var url = \"",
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
        .chain(select_all(&html, "a[href*=\"gdirect\"], a[href*=\"hcloud\"], a[href*=\"hshare\"], a[href*=\"fastdl\"]", Some("href")))
        .chain(select_all(&html, "[data-link^=\"http\"]", Some("data-link")))
        .chain(show_video_urls(&html))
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
            || !full.starts_with("http")
            || is_site_link(trimmed, &full)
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

const HOST_NAMES: &[(&str, &str)] = &[
    ("hubcloud", "HubCloud"),
    ("gamerxyt", "HubCloud"),
    ("vcloud", "V-Cloud"),
    ("gdflix", "GDFlix"),
    ("pixeldrain", "Pixeldrain"),
    ("driveleech", "DriveLeech"),
    ("driveseed", "DriveSeed"),
    ("hubdrive", "HubDrive"),
    ("hubcdn", "HubCDN"),
    ("hblinks", "HBLinks"),
    ("hubstream", "HubStream"),
    ("hdstream4u", "HDStream4u"),
    ("fastdl", "FastDL"),
    ("filepress", "FilePress"),
    ("streamtape", "StreamTape"),
    ("streamwish", "StreamWish"),
    ("filemoon", "FileMoon"),
    ("vidhide", "VidHide"),
    ("mixdrop", "MixDrop"),
    ("mp4upload", "MP4Upload"),
    ("megacloud", "MegaCloud"),
    ("dood", "DoodStream"),
    ("voe.sx", "VOE"),
    ("ok.ru", "OK.ru"),
    ("zilla-networks", "Zilla"),
    ("hcloud", "HCloud"),
    ("gdirect", "GDirect"),
    ("dailymotion", "Dailymotion"),
    ("dmcdn", "Dailymotion"),
    ("workers.dev", "Cloudflare"),
    ("r2.dev", "Cloudflare R2"),
    ("googlevideo", "Google Video"),
    ("googleusercontent", "Google Drive"),
    ("drive.google", "Google Drive"),
    ("111477.xyz", "DahmerMovies"),
];

fn url_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#', ':']).next().unwrap_or_default();
    host.trim_start_matches("www.").to_ascii_lowercase()
}

fn known_host(host: &str) -> Option<&'static str> {
    HOST_NAMES.iter().find(|(key, _)| host.contains(key)).map(|(_, name)| *name)
}

/// Readable name of the hoster behind `url`, e.g. `HubCloud`, or `Luluvdo` for `https://luluvdo.com/e/1`.
pub fn host_label(url: &str) -> String {
    let host = url_host(url);
    if let Some(name) = known_host(&host) {
        return name.into();
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() < 2 || parts.iter().all(|p| p.parse::<u8>().is_ok()) {
        return host;
    }
    // `cdn.site.com` -> `site`, `site.co.uk` -> `site`
    let mut idx = parts.len() - 2;
    if idx > 0 && matches!(parts[idx], "co" | "com" | "net" | "org") {
        idx -= 1;
    }
    let mut chars = parts[idx].chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// Name `link` after where it plays from: `HubCloud [Pixeldrain]`, `Dub [FileMoon]`. The app puts the
/// plugin name (`source`) in front. `page_url` is the hoster page that `link.url` was found on.
fn label_link(link: &mut ruststream_sdk::ExtractorLink, page_url: &str) {
    let text = format!("{} {}", link.name, link.url).to_ascii_lowercase();
    if let Some(q) = [2160, 1080, 720, 480, 360].into_iter().find(|q| text.contains(&format!("{q}p"))) {
        link.quality = q;
    }
    let name = link.name.trim().to_string();
    let lower = name.to_ascii_lowercase();
    let source = link.source.to_ascii_lowercase();
    let is_generic = lower == source
        || lower == format!("{source} stream")
        || matches!(
            lower.as_str(),
            "" | "embed" | "embed player" | "direct" | "stream" | "download" | "download/stream" | "hls" | "server"
        );
    let page_host = host_label(page_url);
    let mut label = if is_generic { page_host.clone() } else { name };
    let mut add = |host: &str| {
        if !host.is_empty() && !label.to_ascii_lowercase().contains(&host.to_ascii_lowercase()) {
            label = format!("{label} [{host}]");
        }
    };
    add(&page_host);
    if let Some(media_host) = known_host(&url_host(&link.url)) {
        add(media_host);
    }
    link.name = label;
}

/// Name links that already are direct media after the host they play from.
pub fn label_links(mut links: Vec<ruststream_sdk::ExtractorLink>) -> Vec<ruststream_sdk::ExtractorLink> {
    for link in &mut links {
        let url = link.url.clone();
        label_link(link, &url);
    }
    links
}

// shortcut: stops after 5 resolved links, but dead hosts can still use up the app's 120 s limit;
// emit links one by one once ruststream_sdk exports `rs_load_links_stream`.
const MAX_RESOLVED_LINKS: usize = 5;
// shortcut: dead hosters must not eat the time limit; needs parallel requests in the host to do better.
const MAX_TRIED_PAGES: usize = 8;

/// Resolve non-direct embed/hoster `ExtractorLink`s into directly playable media links, best quality first.
pub fn resolve_links_list(
    mut links: Vec<ruststream_sdk::ExtractorLink>,
    default_referer: &str,
) -> Vec<ruststream_sdk::ExtractorLink> {
    links.sort_by_key(|l| std::cmp::Reverse(l.quality));
    let mut resolved_count = 0;
    let mut tried_pages = 0;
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
        } else if resolved_count < MAX_RESOLVED_LINKS && tried_pages < MAX_TRIED_PAGES {
            tried_pages += 1;
            let media = resolve_embed_to_media(&link.url, ref_url, 3);
            resolved_count += media.len();
            media
        } else {
            continue;
        };
        for media in resolved {
            if seen.contains(&media) {
                continue;
            }
            seen.push(media.clone());
            let mut item = link.clone();
            item.is_m3u8 = media.contains(".m3u8");
            if media != link.url {
                // Media servers check for the hoster's own page, not for the site that embeds it.
                item.referer = link.url.clone();
            }
            item.url = media;
            label_link(&mut item, &link.url);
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

/// Folder names to try for a title, likeliest first. The site mostly writes `Dune: Part Two` as
/// `Dune - Part Two` or `Dune Part Two`.
fn dahmer_folder_names(title: &str, year: &str) -> Vec<String> {
    let titles = if title.contains(':') {
        vec![title.replace(": ", " - ").replace(':', "-"), title.replace(':', ""), title.to_string()]
    } else {
        vec![title.to_string()]
    };
    let with_year = titles.iter().filter(|_| year.len() == 4).map(|t| format!("{t} ({year})"));
    with_year.chain(titles.iter().cloned()).collect()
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
    let (root, sub_dir) = if kind == "series" {
        ("tvs", format!("Season%20{season}/"))
    } else {
        ("movies", String::new())
    };
    let dir_urls = dahmer_folder_names(title, &clean_year)
        .into_iter()
        .map(|name| format!("https://a.111477.xyz/{root}/{}/{sub_dir}", path_encode(&name)));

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
        let Ok(html) = host::http_request("GET", &dir_url, Some(headers.clone()), None) else {
            continue;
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

/// Extract a 4-digit release year (1920..=2030) from text, preferring bracketed years like `(2024)`.
pub fn extract_year(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let mut fallback: Option<i32> = None;
    let mut i = 0;
    while i + 4 <= bytes.len() {
        if bytes[i..i + 4].iter().all(|b| b.is_ascii_digit()) {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_digit();
            let next_ok = i + 4 == bytes.len() || !bytes[i + 4].is_ascii_digit();
            if prev_ok && next_ok {
                if let Ok(y) = text[i..i + 4].parse::<i32>() {
                    if (1920..=2030).contains(&y) {
                        let bracketed = i > 0
                            && i + 4 < bytes.len()
                            && ((bytes[i - 1] == b'(' && bytes[i + 4] == b')')
                                || (bytes[i - 1] == b'[' && bytes[i + 4] == b']'));
                        if bracketed {
                            return Some(y);
                        }
                        if fallback.is_none() {
                            fallback = Some(y);
                        }
                    }
                }
            }
            i += 4;
        } else {
            i += 1;
        }
    }
    fallback
}

/// Extract a standardized quality badge (`4K`, `1080p`, `720p`, `480p`, `WEB-DL`, `HDRip`, `CAM`) from text.
pub fn extract_quality(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("2160p") || lower.contains("4k") || lower.contains("uhd") {
        Some("4K".into())
    } else if lower.contains("1080p") || lower.contains("fhd") {
        Some("1080p".into())
    } else if lower.contains("720p") || lower.contains("hdrip") {
        Some("720p".into())
    } else if lower.contains("480p") {
        Some("480p".into())
    } else if lower.contains("web-dl") || lower.contains("webdl") || lower.contains("webrip") {
        Some("WEB-DL".into())
    } else if lower.contains("bluray") || lower.contains("blu-ray") || lower.contains("bdrip") {
        Some("BluRay".into())
    } else if lower.contains("hdcam") || lower.contains("camrip") || lower.contains("cam ") {
        Some("CAM".into())
    } else {
        None
    }
}

fn read_uint_at(s: &str, start: usize, max_digits: usize) -> Option<(u32, usize)> {
    let bytes = s.as_bytes();
    let mut i = start;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'-' | b':' | b'#' | b'.' | b'_') {
        i += 1;
    }
    let d_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() && (i - d_start) < max_digits {
        i += 1;
    }
    if i == d_start {
        return None;
    }
    let val = s[d_start..i].parse::<u32>().ok()?;
    Some((val, i))
}

/// Parse a season number from text (e.g. `Season 2`, `S03`, `2nd Season`, `Staffel 1`, `Temporada 2`).
pub fn parse_season_number(text: &str) -> Option<u32> {
    let lower = text.to_ascii_lowercase();
    for kw in ["season", "staffel", "temporada", "saison"] {
        let mut pos = 0;
        while let Some(rel) = lower[pos..].find(kw) {
            let idx = pos + rel;
            let prev_ok = idx == 0 || !lower.as_bytes()[idx - 1].is_ascii_alphabetic();
            if prev_ok {
                if let Some((n, _)) = read_uint_at(&lower, idx + kw.len(), 2) {
                    if (1..=50).contains(&n) {
                        return Some(n);
                    }
                }
            }
            pos = idx + kw.len();
        }
    }
    // Check `S01` / `S1` tokens (avoiding `s1080p` / `s264`)
    let bytes = lower.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b's' && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let mut j = i + 1;
            let d_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() && (j - d_start) < 2 {
                j += 1;
            }
            if j > d_start {
                let next_ok = j == bytes.len()
                    || matches!(
                        bytes[j],
                        b'e' | b' ' | b'-' | b'_' | b'.' | b'/' | b')' | b']' | b':'
                    );
                if next_ok {
                    if let Ok(n) = lower[d_start..j].parse::<u32>() {
                        if (1..=50).contains(&n) {
                            return Some(n);
                        }
                    }
                }
            }
        }
    }
    // Check `2x05` format
    for i in 0..bytes.len() {
        if bytes[i] == b'x' && i > 0 && bytes[i - 1].is_ascii_digit() {
            let mut k = i;
            while k > 0 && bytes[k - 1].is_ascii_digit() {
                k -= 1;
            }
            let prev_ok = k == 0 || !bytes[k - 1].is_ascii_alphanumeric();
            if prev_ok && (i - k) <= 2 {
                if let Some((ep, end)) = read_uint_at(&lower, i + 1, 4) {
                    let next_ok = end == bytes.len() || !bytes[end].is_ascii_alphabetic();
                    if next_ok && ep > 0 && ep < 2000 {
                        if let Ok(s) = lower[k..i].parse::<u32>() {
                            if (1..=50).contains(&s) {
                                return Some(s);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Parse an episode number from text (e.g. `S01E05`, `1x05`, `Episode 12`, `Ep 04`, `E09`).
pub fn parse_episode_number(text: &str) -> Option<u32> {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();

    // 1. SxxEyy or Sxx Eyy
    for i in 0..bytes.len() {
        if bytes[i] == b's' && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let mut j = i + 1;
            let sd = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() && (j - sd) < 2 {
                j += 1;
            }
            if j > sd {
                while j < bytes.len() && matches!(bytes[j], b' ' | b'-' | b'_') {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'e' {
                    if let Some((ep, _)) = read_uint_at(&lower, j + 1, 4) {
                        if ep > 0 {
                            return Some(ep);
                        }
                    }
                }
            }
        }
    }

    // 2. `1x02`
    for i in 0..bytes.len() {
        if bytes[i] == b'x' && i > 0 && bytes[i - 1].is_ascii_digit() {
            let mut k = i;
            while k > 0 && bytes[k - 1].is_ascii_digit() {
                k -= 1;
            }
            if (i - k) <= 2 {
                if let Some((ep, end)) = read_uint_at(&lower, i + 1, 4) {
                    let next_ok = end == bytes.len() || !bytes[end].is_ascii_alphabetic();
                    if next_ok && ep > 0 && ep < 2000 {
                        return Some(ep);
                    }
                }
            }
        }
    }

    // 3. `episode 12`, `ep 12`, `ep.12`
    for kw in ["episode", "episodio", "ep"] {
        let mut pos = 0;
        while let Some(rel) = lower[pos..].find(kw) {
            let idx = pos + rel;
            let prev_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphabetic();
            let after = idx + kw.len();
            let after_ok = after == bytes.len() || !bytes[after].is_ascii_alphabetic();
            if prev_ok && after_ok {
                if let Some((ep, _)) = read_uint_at(&lower, after, 4) {
                    if ep > 0 && ep < 5000 {
                        return Some(ep);
                    }
                }
            }
            pos = after;
        }
    }

    // 4. Standalone `E01` / `E1`
    for i in 0..bytes.len() {
        if bytes[i] == b'e' && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let mut j = i + 1;
            let d_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() && (j - d_start) < 4 {
                j += 1;
            }
            if j > d_start {
                let next_ok = j == bytes.len()
                    || matches!(bytes[j], b' ' | b'-' | b'_' | b'.' | b'/' | b')' | b']' | b':');
                if next_ok {
                    if let Ok(ep) = lower[d_start..j].parse::<u32>() {
                        if ep > 0 && ep < 2000 {
                            return Some(ep);
                        }
                    }
                }
            }
        }
    }

    None
}

/// Parse `(season, episode)` from text.
pub fn parse_season_episode(text: &str) -> (Option<u32>, Option<u32>) {
    (parse_season_number(text), parse_episode_number(text))
}

/// Detect media `tv_type` (`Movie`, `TvSeries`, `Anime`, `AnimeMovie`, `AsianDrama`) from title and URL path.
/// `default_type` is the type of the site section the title was found in; `title` and `url` can refine it.
pub fn detect_tv_type(title: &str, url: &str, default_type: &str) -> String {
    let title = title.to_ascii_lowercase();
    // Path only: hosts such as `movies4u` or `zdkserials` say nothing about a single title.
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = after_scheme.find('/').map_or("", |i| &after_scheme[i..]).to_ascii_lowercase();
    let has = |text: &str, keys: &[&str]| keys.iter().any(|k| text.contains(k));

    let is_series = parse_season_number(&title).is_some()
        || parse_episode_number(&title).is_some()
        || has(&title, &["complete series", "full series", "all episodes", "web series", "web-series", "tv series", "miniseries", "mini series"]);
    let is_movie = !is_series
        && (has(&title, &["full movie", "(movie)", "the movie"])
            || has(&path, &["/movie/", "/movies/", "/film/", "/films/", "full-movie"]));
    let is_series = is_series
        || (!is_movie
            && (parse_season_number(&path).is_some()
                || has(&path, &["/series", "/tvshows", "/tv-shows", "/tv-series", "/tv/", "/web-series", "/serial", "/show/"])));

    let is_anime = default_type.starts_with("Anime")
        || path.contains("/anime")
        || title.split(|c: char| !c.is_alphanumeric()).any(|w| w == "anime");
    let is_drama = has(&path, &["/drama", "/kdrama", "/k-drama", "/cdrama"])
        || has(&title, &["kdrama", "k-drama", "korean drama"]);

    if is_anime {
        if is_movie || (default_type == "AnimeMovie" && !is_series) { "AnimeMovie" } else { "Anime" }
    } else if is_drama {
        "AsianDrama"
    } else if is_series && default_type == "Movie" {
        "TvSeries"
    } else if is_movie {
        "Movie"
    } else {
        default_type
    }
    .into()
}

/// Parse `load_links` `data` which may be a JSON array of URLs or a single URL string.
pub fn parse_link_data(data: &str) -> Vec<String> {
    let trimmed = data.trim();
    if trimmed.starts_with('[') {
        if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(trimmed)
        {
            return arr
                .into_iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    if trimmed.is_empty() {
        vec![]
    } else {
        vec![trimmed.to_string()]
    }
}

/// Sort episodes by `(season, episode)` and deduplicate identical `(season, episode, data)`.
pub fn sort_and_dedup_episodes(episodes: &mut Vec<ruststream_sdk::Episode>) {
    episodes.sort_by_key(|e| (e.season.unwrap_or(1), e.episode.unwrap_or(0)));
    let mut seen: Vec<(u32, u32, String)> = Vec::new();
    episodes.retain(|e| {
        let key = (
            e.season.unwrap_or(1),
            e.episode.unwrap_or(0),
            e.data.clone(),
        );
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
}

fn strip_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Type and episodes of a WordPress/blog post. Links to two or more episodes make a post a series even
/// when its title does not say so; films get no episodes, so their quality links are not shown as such.
pub fn wp_type_and_episodes(
    title: &str,
    url: &str,
    html: &str,
    base_url: &str,
    extra_hosters: &[&str],
) -> (String, Vec<ruststream_sdk::Episode>) {
    let section = og_meta(html, "article:section").unwrap_or_default().to_ascii_lowercase();
    let default_type = if section.contains("anime") {
        "Anime"
    } else if section.contains("series") || section.contains("tv show") {
        "TvSeries"
    } else {
        "Movie"
    };
    let mut tv_type = detect_tv_type(title, url, default_type);
    let (episodes, packs) = collect_wp_episodes(html, base_url, extra_hosters);
    if tv_type.ends_with("Movie") {
        if episodes.len() < 2 {
            return (tv_type, Vec::new());
        }
        tv_type = if tv_type == "Movie" { "TvSeries" } else { "Anime" }.into();
    }
    (tv_type, if episodes.is_empty() { packs } else { episodes })
}

/// Parse WordPress/blog post HTML into properly indexed `(season, episode)` `Episode` entries.
/// Groups multiple hoster links for the same `(season, episode)` into one `Episode` with a JSON URL array.
pub fn extract_wp_series_episodes(
    html: &str,
    base_url: &str,
    extra_hosters: &[&str],
) -> Vec<ruststream_sdk::Episode> {
    let (episodes, packs) = collect_wp_episodes(html, base_url, extra_hosters);
    if episodes.is_empty() { packs } else { episodes }
}

/// Returns (links with an episode number, season packs and other links).
fn collect_wp_episodes(
    html: &str,
    base_url: &str,
    extra_hosters: &[&str],
) -> (Vec<ruststream_sdk::Episode>, Vec<ruststream_sdk::Episode>) {
    const DEFAULT_HOSTERS: &[&str] = &[
        "hubcloud",
        "gdflix",
        "vcloud",
        "hblinks",
        "hubdrive",
        "pixeldrain",
        "driveleech",
        "driveseed",
        "fastdl",
        "gdirect",
        "filepress",
        "hdstream4u",
        "hubstream",
        "gamerxyt",
        "streamtape",
        "dood",
        "mixdrop",
        "workers.dev",
        "r2.dev",
        "111477.xyz",
    ];

    let mut current_season: u32 = 1;
    let mut current_ep: Option<u32> = None;
    let mut last_link_end = 0;
    let mut ep_groups: Vec<(u32, u32, String, Vec<String>)> = Vec::new();
    let mut pack_links: Vec<(u32, String, String)> = Vec::new();

    let lower = html.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find('<') {
        let tag_start = pos + rel;
        let Some(gt_rel) = lower[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + gt_rel + 1;
        let tag_raw = &lower[tag_start..tag_end];

        if tag_raw.starts_with("<h1")
            || tag_raw.starts_with("<h2")
            || tag_raw.starts_with("<h3")
            || tag_raw.starts_with("<h4")
            || tag_raw.starts_with("<h5")
            || tag_raw.starts_with("<strong")
        {
            let close = if tag_raw.starts_with("<h") && tag_raw.len() >= 3 {
                format!("</{}>", &tag_raw[1..3])
            } else {
                "</strong>".to_string()
            };
            if let Some(c_rel) = lower[tag_end..].find(&close) {
                let text = strip_tags(&html[tag_end..tag_end + c_rel]);
                if let Some(s) = parse_season_number(&text) {
                    current_season = s;
                }
            }
        } else if tag_raw.starts_with("<a ") || tag_raw.starts_with("<a>") {
            let close_rel = lower[tag_end..].find("</a>").unwrap_or(0);
            let anchor_full = &html[tag_start..tag_end + close_rel];
            if let Some(href) = select_first(anchor_full, "a", Some("href")) {
                let full = fix_url(base_url, &href);
                let full_low = full.to_ascii_lowercase();
                let is_hoster = is_direct_media_url(&full_low)
                    || DEFAULT_HOSTERS.iter().any(|k| full_low.contains(k))
                    || extra_hosters.iter().any(|k| full_low.contains(&k.to_ascii_lowercase()));

                if is_hoster
                    && !full.starts_with(base_url)
                    && !full_low.contains("t.me/")
                    && !full_low.contains("telegram")
                    && !full_low.contains("how-to-download")
                {
                    let label = strip_tags(&html[tag_end..tag_end + close_rel]);
                    // Never look back past the previous link: its episode number is not ours.
                    let mut ctx_start = tag_start.saturating_sub(180).max(last_link_end);
                    while !html.is_char_boundary(ctx_start) {
                        ctx_start += 1;
                    }
                    last_link_end = tag_end + close_rel;
                    let ctx = strip_tags(&html[ctx_start..tag_start]);
                    let combined = format!("{ctx} {label}");

                    let s_num = parse_season_number(&label)
                        .or_else(|| parse_season_number(&ctx))
                        .unwrap_or(current_season);
                    current_season = s_num;

                    // `Episode 1: [G-Direct] | [V-Cloud]`: only punctuation since the last link, same episode.
                    let same_ep = current_ep.filter(|_| !ctx.chars().any(char::is_alphanumeric));
                    current_ep = parse_episode_number(&label)
                        .or_else(|| parse_episode_number(&combined))
                        .or(same_ep);
                    if let Some(ep_num) = current_ep {
                        if let Some(grp) = ep_groups
                            .iter_mut()
                            .find(|(s, e, _, _)| *s == s_num && *e == ep_num)
                        {
                            if !grp.3.contains(&full) {
                                grp.3.push(full);
                            }
                        } else {
                            let ep_name = if label.is_empty() {
                                format!("S{s_num:02}E{ep_num:02}")
                            } else {
                                format!("S{s_num:02}E{ep_num:02} - {label}")
                            };
                            ep_groups.push((s_num, ep_num, ep_name, vec![full]));
                        }
                    } else if !pack_links.iter().any(|(_, _, u)| u == &full) {
                        let p_name = if label.is_empty() {
                            format!("Season {s_num}")
                        } else {
                            format!("S{s_num:02} - {label}")
                        };
                        pack_links.push((s_num, p_name, full));
                    }
                }
            }
        }
        pos = tag_end;
    }

    let mut episodes: Vec<ruststream_sdk::Episode> = ep_groups
        .into_iter()
        .map(|(s, e, _, urls)| ruststream_sdk::Episode {
            data: serde_json::to_string(&urls).unwrap_or_else(|_| "[]".into()),
            name: None,
            season: Some(s),
            episode: Some(e),
            ..Default::default()
        })
        .collect();
    sort_and_dedup_episodes(&mut episodes);

    // Season packs/quality links are indexed per season
    let mut season_ep_counter: HashMap<u32, u32> = HashMap::new();
    let mut packs = Vec::new();
    for (s, name, url) in pack_links {
        let ep_idx = season_ep_counter.entry(s).or_insert(0);
        *ep_idx += 1;
        packs.push(ruststream_sdk::Episode {
            data: serde_json::to_string(&vec![url]).unwrap_or_else(|_| "[]".into()),
            name: Some(name),
            season: Some(s),
            episode: Some(*ep_idx),
            ..Default::default()
        });
    }
    (episodes, packs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Same parser as the app's `host_html_select`, which is a stub outside wasm.
    pub fn html_select(html: &str, selector: &str, attr: Option<&str>) -> Result<Vec<String>, String> {
        let sel = scraper::Selector::parse(selector).map_err(|e| e.to_string())?;
        Ok(scraper::Html::parse_document(html)
            .select(&sel)
            .filter_map(|el| match attr {
                Some(a) => el.value().attr(a).map(str::to_string),
                None => Some(el.text().collect::<String>().trim().to_string()),
            })
            .collect())
    }

    fn wp_episodes(html: &str) -> Vec<(u32, u32, Vec<String>)> {
        extract_wp_series_episodes(html, "https://x.test", &[])
            .into_iter()
            .map(|e| (e.season.unwrap(), e.episode.unwrap(), parse_link_data(&e.data)))
            .collect()
    }

    #[test]
    fn dahmer_folders_cover_colon_titles() {
        assert_eq!(
            dahmer_folder_names("Dune: Part Two", "2024"),
            [
                "Dune - Part Two (2024)",
                "Dune Part Two (2024)",
                "Dune: Part Two (2024)",
                "Dune - Part Two",
                "Dune Part Two",
                "Dune: Part Two",
            ]
        );
        assert_eq!(dahmer_folder_names("Inception", "2010"), ["Inception (2010)", "Inception"]);
        assert_eq!(dahmer_folder_names("Inception", ""), ["Inception"]);
    }

    #[test]
    fn dot_selects_the_block_itself() {
        let a = "<a href=\"/x\"><p>Name</p></a>";
        assert_eq!(select_first(a, ".", Some("href")).as_deref(), Some("/x"));
        assert_eq!(select_first(a, ".", None).as_deref(), Some("Name"));
        let opt = "<option value=\"3\">E3</option>";
        assert_eq!(select_first(opt, ".", Some("value")).as_deref(), Some("3"));
    }

    #[test]
    fn root_relative_urls_use_the_origin() {
        assert_eq!(fix_url("https://a.test/embed/abc?x=1", "/e/9"), "https://a.test/e/9");
        assert_eq!(fix_url("https://a.test?x=1", "/e/9"), "https://a.test/e/9");
        assert_eq!(fix_url("https://a.test/", "/e/9"), "https://a.test/e/9");
        assert_eq!(fix_url("https://a.test", "e/9"), "https://a.test/e/9");
    }

    #[test]
    fn unpacks_base_36_and_62() {
        let packed = |p: &str, radix: u32| {
            let dict = (0..62).map(|i| format!("w{i}")).collect::<Vec<_>>().join("|");
            unpack_js(&format!("eval(function(p,a,c,k,e,d){{}}('{p}',{radix},62,'{dict}'.split('|'),0,{{}}))"))
        };
        assert_eq!(packed("1 z", 36).as_deref(), Some("w1 w35"));
        assert_eq!(packed("a A Z", 62).as_deref(), Some("w10 w36 w61"));
    }

    #[test]
    fn wp_links_stay_with_their_own_episode() {
        let one = |u: &str| vec![format!("https://hubcloud.test/{u}")];
        assert_eq!(
            wp_episodes(
                "<h4>Episode 1</h4><a href=\"https://hubcloud.test/a\">G-Direct</a> | \
                 <a href=\"https://hubcloud.test/a2\">V-Cloud</a>\
                 <h4>Episode 2</h4><a href=\"https://hubcloud.test/b\">G-Direct</a>\
                 <p>Full pack</p><a href=\"https://hubcloud.test/zip\">Zip</a>"
            ),
            vec![(1, 1, [one("a"), one("a2")].concat()), (1, 2, one("b"))]
        );
        assert_eq!(
            wp_episodes(
                "<h3>Season 1 720p</h3><a href=\"https://hubcloud.test/a\">Zip</a>\
                 <h3>Season 2 720p</h3><a href=\"https://hubcloud.test/b\">Zip</a>"
            ),
            vec![(1, 1, one("a")), (2, 1, one("b"))]
        );
    }

    #[test]
    fn wp_link_labels_name_packs_but_not_episodes() {
        let name = |heading: &str| {
            let html = format!("<h4>{heading}</h4><a href=\"https://hubcloud.test/a\">Download HubCloud&nbsp;</a>");
            extract_wp_series_episodes(&html, "https://x.test", &[]).remove(0).name
        };
        assert_eq!(name("Episode 1"), None);
        assert_eq!(name("Season 1").as_deref(), Some("S01 - Download HubCloud"));
    }

    #[test]
    fn wp_context_cut_inside_a_letter_does_not_panic() {
        for pad in ["", "x", "xx"] {
            let html = format!("{}{pad}<a href=\"https://hubcloud.test/a\">Get</a>", "ह".repeat(100));
            assert_eq!(wp_episodes(&html).len(), 1);
        }
    }

    #[test]
    fn tv_type_comes_from_title_url_and_section() {
        let t = |title, path, default| detect_tv_type(title, &format!("https://movies4u.test{path}"), default);
        assert_eq!(t("Inception (2010)", "/inception", "Movie"), "Movie");
        assert_eq!(t("Dark Season 1", "/dark", "Movie"), "TvSeries");
        assert_eq!(t("Dark", "/dark-season-2-hindi/", "Movie"), "TvSeries");
        assert_eq!(t("Dark", "/dark", "TvSeries"), "TvSeries");
        assert_eq!(t("Viruman (2022) | Full Movie", "/viruman", "TvSeries"), "Movie");
        assert_eq!(t("Star Wars: Episode IV", "/star-wars", "Movie"), "Movie");
        assert_eq!(t("Naruto Season 2", "/naruto", "Anime"), "Anime");
        assert_eq!(t("Naruto the Movie", "/naruto", "Anime"), "AnimeMovie");
        assert_eq!(t("Goblin Season 1", "/k-drama/goblin", "Movie"), "AsianDrama");
        assert_eq!(detect_tv_type("Heat", "https://serial.test/heat", "Movie"), "Movie");
    }

    #[test]
    fn wp_posts_are_series_only_with_real_episodes() {
        let link = |label: &str, id: &str| format!("<h4>{label}</h4><a href=\"https://hubcloud.test/{id}\">Get</a>");
        let kind = |title: &str, html: &str| {
            let (t, eps) = wp_type_and_episodes(title, "https://x.test/p", html, "https://x.test", &[]);
            (t, eps.len())
        };
        let film = link("480p", "a") + &link("1080p", "b");
        let show = link("Episode 1", "a") + &link("Episode 2", "b");
        assert_eq!(kind("Heat (1995)", &film), ("Movie".into(), 0));
        assert_eq!(kind("Dark", &show), ("TvSeries".into(), 2));
        assert_eq!(kind("Dark Season 1", &film), ("TvSeries".into(), 2));
        let in_section = format!("<meta property=\"article:section\" content=\"Web Series\">{film}");
        assert_eq!(kind("Dark", &in_section).0, "TvSeries");
    }

    #[test]
    fn only_real_media_is_taken_from_a_page() {
        let html = r#"<script>var a = {"u":"https:\/\/cdn.test\/a.m3u8?x=1\u0026y=2"};
            var t = "https://{host}/{id}/master.txt", d = "https://test-videos.co.uk/bunny.mp4";
            var i = "https://pub-1.r2.dev/logo.gif", p = "https://pixeldrain.dev/u/abc";
            var r = "https://fastdl.test/dl.php?link=https://video-downloads.googleusercontent.com/F";</script>
            <div data-o="{&quot;url&quot;:&quot;https://cdn.test/b.mp4?x=1&amp;y=2&quot;,&quot;z&quot;:1}"></div>
            <a href="https://1a.r2.cloudflarestorage.com/hub/fe2e09?X-Amz-Date=1&amp;X-Amz-Expires=2">FSL</a>"#;
        assert_eq!(
            extract_media_urls_from_html(html, "https://x.test"),
            [
                "https://cdn.test/a.m3u8?x=1&y=2",
                "https://pixeldrain.com/api/file/abc",
                "https://video-downloads.googleusercontent.com/F",
                "https://cdn.test/b.mp4?x=1&y=2",
                "https://1a.r2.cloudflarestorage.com/hub/fe2e09?X-Amz-Date=1&X-Amz-Expires=2",
            ]
        );
    }

    #[test]
    fn hoster_site_links_are_not_followed() {
        let page = "https://gdflix.vip/file/1";
        assert!(is_site_link(page, "https://new12.gdflix.io/about-us"));
        assert!(is_site_link(page, "https://hubcloud.fans/"));
        assert!(!is_site_link(page, "https://hubcloud.mov/drive/abc"));
        assert!(!is_site_link("https://hubcloud.mov/drive/abc", "https://gamerxyt.com/hubcloud.php?id=1"));
        assert!(!is_site_link("https://a.test/e/1", "https://b.test/?file=1"));
    }

    #[test]
    fn typesense_hits_and_dailymotion_metadata_are_read() {
        let nested = r#"{"hits":[{"document":{"post_title":"Dark (2017) Season 1 720p","permalink":"/dark/"}}]}"#;
        let flat = r#"{"hits":[{"post_title":"Heat (1995)","permalink":"/heat/"},{"id":"1"}]}"#;
        let cards = typesense_cards(nested, "https://x.test", "X");
        assert_eq!((cards[0].url.as_str(), cards[0].tv_type.as_str()), ("https://x.test/dark/", "TvSeries"));
        assert_eq!(typesense_cards(flat, "https://x.test", "X").len(), 1);
        assert!(typesense_cards("<html>", "https://x.test", "X").is_empty());
        let meta = r#"{"qualities":{"auto":[{"type":"application/x-mpegURL","url":"https://cdn.test/a.m3u8"}]}}"#;
        assert_eq!(dailymotion_streams(meta), ["https://cdn.test/a.m3u8"]);
        assert!(dailymotion_streams(r#"{"error":{"code":"DM001"}}"#).is_empty());
    }

    #[test]
    fn links_are_named_after_their_host() {
        let label = |name: &str, url: &str, page: &str| {
            let mut l = ruststream_sdk::ExtractorLink {
                source: "VegaMovies".into(),
                name: name.into(),
                url: url.into(),
                quality: 1080,
                ..Default::default()
            };
            label_link(&mut l, page);
            (l.name, l.quality)
        };
        let px = "https://pixeldrain.com/api/file/a";
        assert_eq!(label("VegaMovies", px, "https://hubcloud.one/v/1"), ("HubCloud [Pixeldrain]".into(), 1080));
        assert_eq!(label("Embed", "https://c.test/a.720p.mp4", "https://www.luluvdo.com/e/1"), ("Luluvdo".into(), 720));
        assert_eq!(label("Dub", "https://c.test/a.mp4", "https://filemoon.sx/e/1"), ("Dub [FileMoon]".into(), 1080));
        assert_eq!(label("VOE", "https://c.test/a.mp4", "https://voe.sx/e/1"), ("VOE".into(), 1080));
        assert_eq!(host_label("https://cdn.site.co.uk/x"), "Site");
        assert_eq!(host_label("https://10.0.0.1:80/x"), "10.0.0.1");
    }

    #[test]
    fn parses_season_and_episode_formats() {
        assert_eq!(parse_season_episode("Breaking Bad S02E07 1080p"), (Some(2), Some(7)));
        assert_eq!(parse_season_episode("Season 3 - Episode 12"), (Some(3), Some(12)));
        assert_eq!(parse_season_episode("2x05 The One"), (Some(2), Some(5)));
        assert_eq!(parse_season_episode("Ep. 09 [720p]"), (None, Some(9)));
        assert_eq!(extract_year("Inception (2010) 1080p"), Some(2010));
        assert_eq!(extract_quality("Dune 2021 2160p WEB-DL"), Some("4K".into()));
    }
}
