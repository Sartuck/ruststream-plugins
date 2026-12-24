use phisher_common::*;
use ruststream_sdk::*;
use serde_json::{json, Value};

const MAIN_URL: &str = "https://www.animedubhindi.link";
const NAME: &str = "AnimeDubHindi";

#[derive(Default)]
pub struct Animedubhindi;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let raw_title = select_first(card, "h2 a", None)?;
            let title = raw_title
                .rsplit_once('(')
                .map(|(l, _)| l.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or(raw_title);
            let href = fix_url(MAIN_URL, &select_first(card, "h2 a", Some("href"))?);
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let card_low = select_first(card, ".", None).unwrap_or_default().to_ascii_lowercase();
            let href_low = href.to_ascii_lowercase();
            let tv_type = if href_low.contains("movie") || card_low.contains("movie") {
                "AnimeMovie"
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

fn collect_links_from_block(block: &str) -> Vec<Value> {
    let hrefs = select_all(block, "a", Some("href"));
    let texts = select_all(block, "a", None);
    hrefs
        .into_iter()
        .enumerate()
        .filter_map(|(i, href)| {
            let h = href.trim();
            if h.is_empty() || h == "#" {
                return None;
            }
            let label = texts
                .get(i)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Stream".into());
            Some(json!({ "name": label, "url": fix_url(MAIN_URL, h) }))
        })
        .collect()
}

impl Provider for Animedubhindi {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Home".into(),
                    data: "".into(),
                    horizontal_images: true,
                },
                MainPageRequest {
                    name: "Anime Series".into(),
                    data: "category/anime/".into(),
                    horizontal_images: true,
                },
                MainPageRequest {
                    name: "Anime Movies".into(),
                    data: "category/movies/".into(),
                    horizontal_images: true,
                },
                MainPageRequest {
                    name: "Hindi Dubbed".into(),
                    data: "category/hindi-dubbed/".into(),
                    horizontal_images: true,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = req.data.trim_matches('/');
        let url = if path.is_empty() {
            if page <= 1 {
                format!("{MAIN_URL}/")
            } else {
                format!("{MAIN_URL}/page/{page}/")
            }
        } else if page <= 1 {
            format!("{MAIN_URL}/{path}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Home".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = og_meta(&html, "og:title")
            .or_else(|| select_first(&html, "h1", None))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "div.entry-content img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.entry-content p", None);

        let mut episodes = Vec::new();
        if let Some(iframe_url) = select_first(&html, "div.wp-block-button a", Some("href")) {
            let target = fix_url(MAIN_URL, &iframe_url);
            if let Ok(ep_doc) = host::http_get(&target) {
                for (idx, card) in extract_blocks(&ep_doc, "div", Some("pro-ep-card"))
                    .into_iter()
                    .enumerate()
                {
                    let links = collect_links_from_block(card);
                    if links.is_empty() {
                        continue;
                    }
                    let ep_name = select_first(card, ".pro-ep-title", None)
                        .unwrap_or_else(|| format!("Episode {}", idx + 1));
                    episodes.push(Episode {
                        data: Value::Array(links).to_string(),
                        name: Some(ep_name),
                        season: Some(1),
                        episode: Some((idx + 1) as u32),
                        ..Default::default()
                    });
                }

                if episodes.is_empty() {
                    for (idx, grp) in extract_blocks(&ep_doc, "div", Some("wp-block-group"))
                        .into_iter()
                        .enumerate()
                    {
                        let ep_name = select_first(grp, "h4", None);
                        if ep_name.is_none() {
                            continue;
                        }
                        let links = collect_links_from_block(grp);
                        if links.is_empty() {
                            continue;
                        }
                        episodes.push(Episode {
                            data: Value::Array(links).to_string(),
                            name: ep_name,
                            season: Some(1),
                            episode: Some((idx + 1) as u32),
                            ..Default::default()
                        });
                    }
                }

                if episodes.is_empty() {
                    let links = collect_links_from_block(&ep_doc);
                    if !links.is_empty() {
                        episodes.push(Episode {
                            data: Value::Array(links).to_string(),
                            name: Some(title.clone()),
                            season: Some(1),
                            episode: Some(1),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        let tv_type = if episodes.len() > 1 { "Anime" } else { "AnimeMovie" };
        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(data) else {
            return Ok(vec![]);
        };
        let mut links = Vec::new();
        for item in items {
            let Some(u) = item.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            let label = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Stream")
                .to_string();
            links.push(ExtractorLink {
                source: NAME.into(),
                name: label,
                url: u.into(),
                referer: format!("{MAIN_URL}/"),
                quality: 1080,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Animedubhindi);
