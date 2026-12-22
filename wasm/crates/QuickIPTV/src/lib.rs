use std::collections::HashMap;
use ruststream_sdk::*;
use serde_json::{json, Value};

const MAIN_URL: &str = "https://raw.githubusercontent.com/dtankdempse/streamed-su-sports/refs/heads/main/vlc_playlist.m3u8";
const NAME: &str = "QuickIPTV";

const PLAYLISTS: &[(&str, &str)] = &[
    (
        "Sports IPTV",
        "https://raw.githubusercontent.com/dtankdempse/streamed-su-sports/refs/heads/main/vlc_playlist.m3u8",
    ),
    (
        "Pirate IPTV",
        "https://raw.githubusercontent.com/FunctionError/PiratesTvPlus/refs/heads/main/PiratesPlus.m3u",
    ),
    (
        "Sony IPTV",
        "https://raw.githubusercontent.com/SonyIPTV/Sony-IPTV-Live/refs/heads/main/Sony%20IPTV%20Live.m3u",
    ),
    (
        "Japan IPTV",
        "https://raw.githubusercontent.com/luongz/iptv-jp/refs/heads/main/jp.m3u",
    ),
];

#[derive(Default)]
pub struct QuickIPTV;

fn extract_attr(line: &str, key: &str) -> Option<String> {
    let pat = format!("{key}=\"");
    let start = line.find(&pat)? + pat.len();
    let end = line[start..].find('"')?;
    let val = line[start..start + end].trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

fn parse_m3u(content: &str) -> Vec<SearchResponse> {
    let mut items = Vec::new();
    let mut cur_title: Option<String> = None;
    let mut cur_logo: Option<String> = None;
    let mut cur_ua: Option<String> = None;
    let mut cur_ref: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXTINF:") {
            cur_logo = extract_attr(line, "tvg-logo");
            let title = line
                .rsplit(',')
                .next()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Channel".into());
            cur_title = Some(title);
            cur_ua = None;
            cur_ref = None;
        } else if let Some(rest) = line.strip_prefix("#EXTVLCOPT:http-user-agent=") {
            cur_ua = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("#EXTVLCOPT:http-referrer=") {
            cur_ref = Some(rest.trim().to_string());
        } else if !line.starts_with('#') {
            if let Some(title) = cur_title.take() {
                let payload = json!({
                    "title": title,
                    "url": line,
                    "logo": cur_logo.take(),
                    "userAgent": cur_ua.take(),
                    "referer": cur_ref.take().unwrap_or_else(|| "https://embedme.top/".into()),
                });
                let poster = payload
                    .get("logo")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                items.push(SearchResponse {
                    name: title,
                    url: payload.to_string(),
                    api_name: NAME.into(),
                    tv_type: "Live".into(),
                    poster_url: poster,
                    ..Default::default()
                });
            }
        }
    }
    items
}

impl Provider for QuickIPTV {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Live".into()],
            has_main_page: true,
            main_pages: PLAYLISTS
                .iter()
                .map(|&(name, url)| MainPageRequest {
                    name: name.into(),
                    data: url.into(),
                    horizontal_images: true,
                })
                .collect(),
        }
    }

    fn get_main_page(&self, _page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        if !req.data.is_empty() {
            let body = host::http_get(&req.data)?;
            let list = parse_m3u(&body);
            let fallback_name = PLAYLISTS
                .iter()
                .find(|&&(_, u)| u == req.data)
                .map(|&(n, _)| n)
                .unwrap_or("Sports IPTV");
            return Ok(HomePageResponse {
                items: vec![HomePageList {
                    name: if req.name.is_empty() { fallback_name.into() } else { req.name },
                    list,
                    is_horizontal_images: req.horizontal_images,
                }],
                has_next: false,
            });
        }

        let mut items = Vec::new();
        for &(label, url) in PLAYLISTS {
            if !req.name.is_empty() && req.name != label {
                continue;
            }
            if let Ok(body) = host::http_get(url) {
                let list = parse_m3u(&body);
                if !list.is_empty() {
                    items.push(HomePageList {
                        name: label.into(),
                        list,
                        is_horizontal_images: true,
                    });
                }
            }
        }
        Ok(HomePageResponse {
            items,
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = query.trim().to_ascii_lowercase();
        let mut results = Vec::new();
        for &(_label, url) in PLAYLISTS {
            if let Ok(body) = host::http_get(url) {
                for item in parse_m3u(&body) {
                    if q.is_empty() || item.name.to_ascii_lowercase().contains(&q) {
                        results.push(item);
                    }
                }
            }
        }
        Ok(results)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let val: Value = serde_json::from_str(url).unwrap_or(Value::Null);
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Live Channel")
            .to_string();
        let poster = val
            .get("logo")
            .and_then(|v| v.as_str())
            .map(str::to_string);

        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Live".into(),
            poster_url: poster,
            episodes: vec![Episode {
                data: url.into(),
                name: Some(title),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let val: Value = serde_json::from_str(data).unwrap_or(Value::Null);
        let Some(stream_url) = val.get("url").and_then(|v| v.as_str()) else {
            return Ok(vec![]);
        };
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(NAME);
        let referer = val
            .get("referer")
            .and_then(|v| v.as_str())
            .unwrap_or("https://embedme.top/");
        let mut headers = HashMap::new();
        if let Some(ua) = val.get("userAgent").and_then(|v| v.as_str()) {
            headers.insert("User-Agent".into(), ua.into());
        }
        Ok(vec![ExtractorLink {
            source: NAME.into(),
            name: title.into(),
            url: stream_url.into(),
            referer: referer.into(),
            quality: 1080,
            is_m3u8: stream_url.contains(".m3u8"),
            headers,
        }])
    }
}

export_provider!(QuickIPTV);
