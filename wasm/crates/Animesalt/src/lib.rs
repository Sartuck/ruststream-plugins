use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://animesalt.cx";
const NAME: &str = "Animesalt";

#[derive(Default)]
pub struct Animesalt;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "header h2", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("data-lazy-src")))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let href_low = href.to_ascii_lowercase();
            let card_low = select_first(card, ".", None).unwrap_or_default().to_ascii_lowercase();
            let tv_type = if href_low.contains("/movies/") || card_low.contains("movie") {
                "AnimeMovie"
            } else if href_low.contains("/cartoon/") || card_low.contains("cartoon") {
                "Cartoon"
            } else {
                "Anime"
            };
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

fn url_decode(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(hex) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if b[i] == b'+' {
            bytes.push(b' ');
            i += 1;
            continue;
        }
        bytes.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

impl Provider for Animesalt {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["AnimeMovie".into(), "Anime".into(), "Cartoon".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "On-Air Shows".into(),
                    data: "category/status/ongoing".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "series/?type=anime".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Cartoon".into(),
                    data: "series/?type=cartoon".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "movies".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "category/status/ongoing"
        } else {
            req.data.trim_matches('/')
        };
        let url = if let Some((left, right)) = data.split_once("/?type=") {
            format!("{MAIN_URL}/{left}/page/{page}/?type={right}")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "On-Air Shows".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/wp-admin/admin-ajax.php");
        let body = format!(
            "action=torofilm_infinite_scroll&page={page}&per_page=12&query_type=search&query_args%5Bs%5D={}",
            url_encode(query)
        );
        let mut headers = HashMap::new();
        headers.insert("Content-Type".into(), "application/x-www-form-urlencoded".into());
        let resp = host::http_request("POST", &url, Some(headers), Some(&body))?;
        let val: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
        let html = val.pointer("/data/content").or_else(|| val.get("data")).and_then(|v| v.as_str()).unwrap_or(&resp);
        Ok(parse_cards(html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.entry-title", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "div.post-thumbnail img", Some("data-src")))
            .or_else(|| select_first(&html, "div.post-thumbnail img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.description p", None)
            .or_else(|| select_first(&html, "div.entry-content p", None))
            .or_else(|| og_meta(&html, "og:description"));

        let mut episodes = Vec::new();
        for (idx, ep_html) in extract_blocks(&html, "article", None).into_iter().enumerate() {
            let Some(href) = select_first(ep_html, "a", Some("href")) else { continue };
            if !href.contains("/episode") && !ep_html.contains("episodes") {
                continue;
            }
            let ep_name = select_first(ep_html, "header h2", None)
                .or_else(|| select_first(ep_html, "span.num-epi", None));
            let (s, e) = ep_name
                .as_deref()
                .map(parse_season_episode)
                .unwrap_or((None, None));
            let (s_url, e_url) = parse_season_episode(&href);
            episodes.push(Episode {
                data: fix_url(MAIN_URL, &href),
                name: ep_name,
                season: s.or(s_url).or(Some(1)),
                episode: e.or(e_url).or(Some((idx + 1) as u32)),
                ..Default::default()
            });
        }
        sort_and_dedup_episodes(&mut episodes);

        let is_movie = episodes.is_empty();
        if is_movie {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: if is_movie { "AnimeMovie".into() } else { "Anime".into() },
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        let mut srcs = select_all(&html, "iframe", Some("src"));
        srcs.extend(select_all(&html, "iframe", Some("data-src")));

        for raw_src in srcs {
            let src = raw_src.trim();
            if src.is_empty() {
                continue;
            }
            if let Some(after_data) = src.split("data=").nth(1) {
                let raw_data = url_decode(after_data.split('&').next().unwrap_or(after_data));
                if let Ok(decoded) = host::base64_decode(&raw_data) {
                    if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&decoded) {
                        for item in arr {
                            let lang = item.get("language").and_then(|v| v.as_str()).unwrap_or("Stream");
                            let link = item
                                .get("link")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .replace("\\/", "/");
                            if !link.is_empty() {
                                links.push(ExtractorLink {
                                    source: NAME.into(),
                                    name: lang.into(),
                                    url: fix_url(MAIN_URL, &link),
                                    referer: format!("{MAIN_URL}/"),
                                    quality: 720,
                                    is_m3u8: link.contains(".m3u8"),
                                    ..Default::default()
                                });
                            }
                        }
                        continue;
                    }
                }
            }
            let full = fix_url(MAIN_URL, src);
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
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Animesalt);
