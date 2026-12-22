use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;
use std::collections::HashMap;

const MAIN_URL: &str = "https://new1.hdhub4u.free";
const NAME: &str = "HDHub4U";

#[derive(Default)]
pub struct HDhub4u;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "li", Some("thumb"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "figcaption p, figcaption a, figure a", None)
                .or_else(|| select_first(card, "figure a", Some("aria-label")))
                .or_else(|| select_first(card, "figure img", Some("alt")))?;
            let raw_href = select_first(card, "figure a, figcaption a", Some("href"))?;
            let href = fix_url(MAIN_URL, &raw_href);
            let poster = select_first(card, "figure img, img", Some("src"))
                .or_else(|| select_first(card, "figure img, img", Some("data-src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = detect_tv_type(&title, &href, default_type);
            let year = extract_year(&title);
            let quality = extract_quality(&title);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                quality,
                year,
            })
        })
        .collect()
}

impl Provider for HDhub4u {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest".into(),
                    data: "".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Bollywood".into(),
                    data: "category/bollywood-movies/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hollywood".into(),
                    data: "category/hollywood-movies/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "South Hindi Dubbed".into(),
                    data: "category/south-hindi-movies/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Web Series".into(),
                    data: "category/web-series/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "category/anime/".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = req.data.trim_start_matches('/');
        let url = if path.is_empty() {
            format!("{MAIN_URL}/page/{page}/")
        } else {
            format!("{MAIN_URL}/{path}page/{page}/")
        };
        let default_type = if path.contains("web-series") || path.contains("series") {
            "TvSeries"
        } else if path.contains("anime") {
            "Anime"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Latest".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = format!(
            "https://search.pingora.fyi/collections/post/documents/search?q={q}&query_by=post_title,category&query_by_weights=4,2&sort_by=sort_by_date:desc&limit=15&highlight_fields=none&use_cache=true&page={page}"
        );
        let mut headers = HashMap::new();
        headers.insert("Referer".into(), format!("{MAIN_URL}/"));
        if let Ok(body) = host::http_request("GET", &url, Some(headers), None) {
            if let Ok(val) = serde_json::from_str::<Value>(&body) {
                if let Some(hits) = val.get("hits").and_then(|v| v.as_array()) {
                    let out: Vec<SearchResponse> = hits
                        .iter()
                        .filter_map(|hit| {
                            let doc = hit.get("document")?;
                            let title = doc.get("post_title").and_then(|v| v.as_str())?.to_string();
                            let link = doc.get("permalink").and_then(|v| v.as_str())?;
                            let full_url = fix_url(MAIN_URL, link);
                            let poster = doc
                                .get("post_thumbnail")
                                .and_then(|v| v.as_str())
                                .map(|p| fix_url(MAIN_URL, p));
                            let tv_type = detect_tv_type(&title, &full_url, "Movie");
                            let year = extract_year(&title);
                            let quality = extract_quality(&title);
                            Some(SearchResponse {
                                name: title,
                                url: full_url,
                                api_name: NAME.into(),
                                tv_type,
                                poster_url: poster,
                                quality,
                                year,
                            })
                        })
                        .collect();
                    if !out.is_empty() {
                        return Ok(out);
                    }
                }
            }
        }
        let html = host::http_get(&format!("{MAIN_URL}/?s={q}"))?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.page-title, h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "img.aligncenter, p img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let tv_type = detect_tv_type(&title, url, "Movie");

        let mut episodes = if tv_type != "Movie" {
            extract_wp_series_episodes(&html, MAIN_URL, &["hdstream4u", "hubstream"])
        } else {
            Vec::new()
        };

        if episodes.is_empty() {
            let mut links: Vec<String> = Vec::new();
            for href in select_all(
                &html,
                "a[href*=hblinks], a[href*=hubcloud], a[href*=hdstream4u], a[href*=hubstream]",
                Some("href"),
            ) {
                let full = fix_url(MAIN_URL, &href);
                if !links.contains(&full) {
                    links.push(full);
                }
            }
            let data_json = serde_json::to_string(&links).unwrap_or_else(|_| "[]".into());
            episodes.push(Episode {
                data: data_json,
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
        let urls = parse_link_data(data);

        let mut links = Vec::new();
        for u in urls {
            if u.starts_with("http") {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: u.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: u.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(HDhub4u);
