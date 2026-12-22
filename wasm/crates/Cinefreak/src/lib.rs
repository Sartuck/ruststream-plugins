use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://cinefreak.net";
const NAME: &str = "Cinefreak";

#[derive(Default)]
pub struct Cinefreak;

fn default_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert(
        "User-Agent".into(),
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".into(),
    );
    h.insert("Cookie".into(), "xla=s4t".into());
    h
}

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let mut out = Vec::new();
    for a in extract_blocks(html, "a", None) {
        if !a.contains("<h3") {
            continue;
        }
        let Some(href) = select_first(a, "a", Some("href")) else { continue };
        let Some(title) = select_first(a, "h3", None) else { continue };
        let poster = select_first(a, "img", Some("data-lazy-src"))
            .or_else(|| select_first(a, "img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p).replace("/w185/", "/w500/"));
        let quality = select_first(a, "div.quality-badges span", None)
            .or_else(|| extract_quality(&title));
        let full_url = fix_url(MAIN_URL, &href);
        let tv_type = detect_tv_type(&title, &full_url, default_type);
        let year = extract_year(&title);
        out.push(SearchResponse {
            name: title,
            url: full_url,
            api_name: NAME.into(),
            tv_type,
            poster_url: poster,
            quality,
            year,
        });
    }
    out
}

impl Provider for Cinefreak {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "bn".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Home".into(), data: "".into(), horizontal_images: false },
                MainPageRequest { name: "Movies".into(), data: "movies".into(), horizontal_images: false },
                MainPageRequest { name: "Web Series".into(), data: "series".into(), horizontal_images: false },
                MainPageRequest { name: "Anime".into(), data: "category/anime".into(), horizontal_images: false },
                MainPageRequest { name: "Bangla Movies".into(), data: "category/bangla".into(), horizontal_images: false },
                MainPageRequest { name: "Hindi Dubbed".into(), data: "category/hindi-dubbed".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = req.data.trim_matches('/');
        let url = if data.is_empty() {
            if page <= 1 {
                MAIN_URL.to_string()
            } else {
                format!("{MAIN_URL}/page/{page}/")
            }
        } else if page <= 1 {
            format!("{MAIN_URL}/{data}/")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}/")
        };
        let default_type = if data.contains("anime") {
            "Anime"
        } else if data.contains("series") {
            "TvSeries"
        } else {
            "Movie"
        };
        let html = host::http_request("GET", &url, Some(default_headers()), None)?;
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Home".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = format!("{MAIN_URL}/search-api.php?q={q}&pg={page}");
        let mut h = default_headers();
        h.insert("Accept".into(), "application/json".into());
        h.insert("Referer".into(), format!("{MAIN_URL}/fast-search/?q={q}"));
        let resp = host::http_request("GET", &url, Some(h), None)?;
        let val: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
        let mut out = Vec::new();
        for key in ["results", "suggested"] {
            if let Some(arr) = val.get(key).and_then(|v| v.as_array()) {
                for item in arr {
                    let Some(slug) = item.get("l").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    let title = item
                        .get("t")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(slug);
                    let poster = item
                        .get("i")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| fix_url(MAIN_URL, s));
                    let quality = item
                        .get("q")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    let item_url = format!("{MAIN_URL}/{slug}/");
                    let tv_type = detect_tv_type(title, &item_url, "Movie");
                    out.push(SearchResponse {
                        name: title.into(),
                        url: item_url,
                        api_name: NAME.into(),
                        tv_type,
                        poster_url: poster,
                        quality,
                        ..Default::default()
                    });
                }
            }
        }
        Ok(out)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_request("GET", url, Some(default_headers()), None)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "img", Some("data-lazy-src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let tv_type = detect_tv_type(&title, url, "Movie");

        let mut episodes = if tv_type != "Movie" {
            extract_wp_series_episodes(&html, MAIN_URL, &["cinecloud", "hubcdn", "neodrive"])
        } else {
            Vec::new()
        };

        if episodes.is_empty() {
            let mut links = Vec::new();
            for href in select_all(&html, "a[href]", Some("href")) {
                let l = href.to_ascii_lowercase();
                if l.contains("cinecloud")
                    || l.contains("hubcloud")
                    || l.contains("hubdrive")
                    || l.contains("hubcdn")
                    || l.contains("pixeldrain")
                    || l.contains("neodrive")
                {
                    links.push(serde_json::json!({ "href": href }));
                }
            }
            let ep_data = if links.is_empty() {
                url.to_string()
            } else {
                serde_json::json!({ "links": links }).to_string()
            };
            episodes.push(Episode {
                data: ep_data,
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
            });
        }

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type,
            plot,
            poster_url: poster,
            year,
            episodes,
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let mut links = Vec::new();
        if data.trim_start().starts_with('[') {
            for full in parse_link_data(data) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Embed".into(),
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: full.contains(".m3u8"),
                    ..Default::default()
                });
            }
            return Ok(resolve_links_list(links, MAIN_URL));
        }
        if let Ok(val) = serde_json::from_str::<Value>(data) {
            if let Some(arr) = val.get("links").and_then(|v| v.as_array()) {
                for item in arr {
                    let Some(href) = item.get("href").or_else(|| item.get("url")).and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let full = fix_url(MAIN_URL, href);
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "Embed".into(),
                        url: full.clone(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 1080,
                        is_m3u8: full.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
            return Ok(links);
        }

        let html = host::http_request("GET", data, Some(default_headers()), None)?;
        for src in select_all(&html, "iframe", Some("src")) {
            let full = fix_url(MAIN_URL, &src);
            if !full.is_empty() {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Embed".into(),
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 720,
                    is_m3u8: full.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Cinefreak);
