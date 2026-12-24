use std::collections::BTreeMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://dudefilms.tours";
const NAME: &str = "Dudefilms";

#[derive(Default)]
pub struct Dudefilms;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("simple-grid-grid-post"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "h3 a", Some("href"))?);
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = detect_tv_type(&title, &href, default_type);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

fn extract_first_number_after(text: &str, keywords: &[&str]) -> Option<u32> {
    let lower = text.to_ascii_lowercase();
    for kw in keywords {
        if let Some(idx) = lower.find(kw) {
            let rest = text[idx + kw.len()..].trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u32>() {
                return Some(n);
            }
        }
    }
    None
}

impl Provider for Dudefilms {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "HomePage".into(), data: "".into(), horizontal_images: false },
                MainPageRequest { name: "Bollywood".into(), data: "category/bollywood".into(), horizontal_images: false },
                MainPageRequest { name: "Hollywood".into(), data: "category/hollywood".into(), horizontal_images: false },
                MainPageRequest { name: "South Indian".into(), data: "category/south-indian".into(), horizontal_images: false },
                MainPageRequest { name: "Web Series".into(), data: "category/web-series".into(), horizontal_images: false },
                MainPageRequest { name: "Dual Audio".into(), data: "category/dual-audio".into(), horizontal_images: false },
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
        let default_type = if path.contains("web-series") || path.contains("series") {
            "TvSeries"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "HomePage".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/?s={q}")
        } else {
            format!("{MAIN_URL}/page/{page}/?s={q}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "#movie_title > a", None)
            .or_else(|| select_first(&html, "h1.post-title a", None))
            .or_else(|| select_first(&html, "h1", None))
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, ".kno-rdesc .kno-rdesc", None)
            .or_else(|| select_first(&html, "#summary", None));

        // Check for series season headings (<h4>Season N</h4> followed by <p>...<a class="maxbutton">...</p>)
        let mut season_pages: Vec<(u32, String)> = Vec::new();
        let h4_blocks = extract_blocks(&html, "h4", None);
        for h4 in &h4_blocks {
            let h4_text = select_first(h4, "h4", None).unwrap_or_default();
            let Some(season_num) = extract_first_number_after(&h4_text, &["season"]) else {
                continue;
            };
            if let Some(pos) = html.find(h4) {
                let after = &html[pos + h4.len()..];
                let end_pos = after.find("<h4").unwrap_or(after.len());
                let section = &after[..end_pos];
                for btn in select_all(section, "a.maxbutton", Some("href")) {
                    let resolved = fix_url(MAIN_URL, &btn);
                    if !resolved.is_empty() && !season_pages.iter().any(|(_, u)| u == &resolved) {
                        season_pages.push((season_num, resolved));
                    }
                }
            }
        }

        if !season_pages.is_empty() {
            let mut ep_map: BTreeMap<(u32, u32), Vec<String>> = BTreeMap::new();
            for (season_num, sp_url) in season_pages {
                if let Ok(sp_html) = host::http_get(&sp_url) {
                    for ep_btn in extract_blocks(&sp_html, "a", Some("maxbutton-ep")) {
                        let btn_text = select_first(ep_btn, "a", None).unwrap_or_default();
                        let Some(ep_num) =
                            extract_first_number_after(&btn_text, &["episode", "ep", "e"])
                        else {
                            continue;
                        };
                        if let Some(ep_href) = select_first(ep_btn, "a", Some("href")) {
                            let resolved = fix_url(MAIN_URL, &ep_href);
                            if !resolved.is_empty() {
                                ep_map
                                    .entry((season_num, ep_num))
                                    .or_default()
                                    .push(resolved);
                            }
                        }
                    }
                }
            }
            if !ep_map.is_empty() {
                let episodes = ep_map
                    .into_iter()
                    .map(|((s, e), urls)| Episode {
                        data: serde_json::to_string(&urls).unwrap_or_default(),
                        name: Some(format!("Episode {e}")),
                        season: Some(s),
                        episode: Some(e),
                        ..Default::default()
                    })
                    .collect();
                return Ok(with_details(LoadResponse {
                    name: title,
                    url: url.into(),
                    api_name: NAME.into(),
                    tv_type: "TvSeries".into(),
                    plot,
                    poster_url: poster,
                    episodes,
                    ..Default::default()
                }));
            }
        }

        // Movie: resolve a.maxbutton links
        let mut resolved_urls: Vec<String> = Vec::new();
        for btn_href in select_all(&html, "a.maxbutton", Some("href")) {
            let page_url = fix_url(MAIN_URL, &btn_href);
            if page_url.is_empty() {
                continue;
            }
            if let Ok(sub_html) = host::http_get(&page_url) {
                let sub_links = select_all(&sub_html, "a.maxbutton", Some("href"));
                if sub_links.is_empty() {
                    if !resolved_urls.contains(&page_url) {
                        resolved_urls.push(page_url);
                    }
                } else {
                    for sl in sub_links {
                        let u = fix_url(MAIN_URL, &sl);
                        if !u.is_empty() && !resolved_urls.contains(&u) {
                            resolved_urls.push(u);
                        }
                    }
                }
            }
        }
        let ep_data = serde_json::to_string(&resolved_urls).unwrap_or_else(|_| "[]".into());

        Ok(with_details(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
            plot,
            poster_url: poster,
            episodes: vec![Episode {
                data: ep_data,
                name: Some(title),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let urls: Vec<String> = match serde_json::from_str::<Value>(data) {
            Ok(Value::Array(arr)) => arr
                .into_iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            _ => vec![data.to_string()],
        };
        let links = urls
            .into_iter()
            .filter(|u| !u.is_empty())
            .map(|u| {
                let is_m3u8 = u.contains(".m3u8");
                ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: u,
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8,
                    ..Default::default()
                }
            })
            .collect();
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Dudefilms);
