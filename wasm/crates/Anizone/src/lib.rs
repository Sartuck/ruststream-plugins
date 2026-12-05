use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://anizone.to";
const NAME: &str = "Anizone";

#[derive(Default)]
pub struct Anizone;

fn parse_livewire_items(json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let mut out = Vec::new();
    let Some(dispatches) = val
        .get("components")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("effects"))
        .and_then(|e| e.get("dispatches"))
        .and_then(|d| d.as_array()) else {
        return out;
    };
    for d in dispatches {
        let dname = d.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if dname != "filters-reset" && dname != "items-loaded" {
            continue;
        }
        let Some(items) = d
            .get("params")
            .and_then(|p| p.get("items"))
            .and_then(|i| i.as_array()) else {
            continue;
        };
        for item in items {
            let Some(slug) = item.get("slug").and_then(|v| v.as_str()) else { continue };
            let title = item
                .get("title_list")
                .and_then(|tl| tl.get("1"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| item.get("main_title").and_then(|v| v.as_str()))
                .unwrap_or("Anime");
            let cover = item
                .get("cover")
                .and_then(|v| v.as_str())
                .map(|s| fix_url(MAIN_URL, s));
            out.push(SearchResponse {
                name: title.into(),
                url: format!("{MAIN_URL}/anime/{slug}"),
                api_name: NAME.into(),
                tv_type: "Anime".into(),
                poster_url: cover,
                ..Default::default()
            });
        }
    }
    out
}

fn livewire_query(updates: Value) -> Result<Vec<SearchResponse>, String> {
    let init_html = host::http_get(&format!("{MAIN_URL}/anime"))?;
    let token = select_first(&init_html, "meta[name=csrf-token]", Some("content"))
        .or_else(|| select_first(&init_html, "script[data-csrf]", Some("data-csrf")))
        .unwrap_or_default();
    let snapshots = select_all(&init_html, "div[wire:snapshot]", Some("wire:snapshot"));
    let snapshot = snapshots
        .iter()
        .map(|s| s.replace("&quot;", "\""))
        .find(|s| s.contains("\"name\":\"pages."))
        .or_else(|| snapshots.last().map(|s| s.replace("&quot;", "\"")))
        .unwrap_or_default();

    let payload = serde_json::json!({
        "_token": token,
        "components": [{
            "snapshot": snapshot,
            "updates": updates,
            "calls": []
        }]
    });
    let mut headers = HashMap::new();
    headers.insert("Content-Type".into(), "application/json".into());
    headers.insert("Accept".into(), "application/json".into());
    headers.insert("X-Requested-With".into(), "XMLHttpRequest".into());
    headers.insert("X-Livewire".into(), "true".into());
    headers.insert("X-CSRF-TOKEN".into(), token);
    headers.insert("Origin".into(), MAIN_URL.into());
    headers.insert("Referer".into(), format!("{MAIN_URL}/anime"));

    let resp = host::http_request(
        "POST",
        &format!("{MAIN_URL}/livewire/update"),
        Some(headers),
        Some(&payload.to_string()),
    )?;
    Ok(parse_livewire_items(&resp))
}

impl Provider for Anizone {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, _page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let t = if req.data.is_empty() { "2" } else { req.data.as_str() };
        let list = livewire_query(serde_json::json!({
            "type": t,
            "search": ""
        }))
        .unwrap_or_default();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest TV Series".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        livewire_query(serde_json::json!({
            "search": query,
            "type": "0"
        }))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None).unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "main img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, ".sr-only + div", None)
            .or_else(|| og_meta(&html, "og:description"));

        let mut episodes = Vec::new();
        for (idx, href) in select_all(&html, "a[href]", Some("href")).into_iter().enumerate() {
            if !href.contains("/anime/") || href.trim_end_matches('/') == url.trim_end_matches('/') {
                continue;
            }
            let full = fix_url(MAIN_URL, &href);
            episodes.push(Episode {
                data: full,
                name: Some(format!("Episode {}", idx + 1)),
                season: Some(1),
                episode: Some((idx + 1) as u32),
                ..Default::default()
            });
        }

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Anime".into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for src in select_all(&html, "video source, video, iframe", Some("src")) {
            let trimmed = src.trim();
            if trimmed.is_empty() {
                continue;
            }
            let full = fix_url(MAIN_URL, trimmed);
            links.push(ExtractorLink {
                source: NAME.into(),
                name: if full.contains(".m3u8") { "HLS".into() } else { "Stream".into() },
                url: full.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 1080,
                is_m3u8: full.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Anizone);
