use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://hianime.fm";
const NAME: &str = "HiAnime";

#[derive(Default)]
pub struct HiAnime;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("flw-item"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3.film-name a", None)
                .or_else(|| select_first(card, ".film-name a", None))?;
            let href = select_first(card, "h3.film-name a", Some("href"))
                .or_else(|| select_first(card, "a.film-poster-ahref", Some("href")))?;
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let fdi = select_first(card, "span.fdi-item", None)
                .unwrap_or_default()
                .to_ascii_lowercase();
            let tv_type = if fdi == "movie" {
                "AnimeMovie"
            } else if fdi == "ova" || fdi == "ona" || fdi == "special" {
                "OVA"
            } else if fdi == "tv" {
                "Anime"
            } else {
                default_type
            };
            Some(SearchResponse {
                name: title,
                url: fix_url(MAIN_URL, &href),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for HiAnime {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Recently Updated".into(),
                    data: "recently-updated?page=".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Most Popular".into(),
                    data: "most-popular?page=".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Airing".into(),
                    data: "top-airing?page=".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "movie?page=".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "TV Series".into(),
                    data: "tv?page=".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "OVA".into(),
                    data: "ova?page=".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "ONA".into(),
                    data: "ona?page=".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Special".into(),
                    data: "special?page=".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let url = if req.data.is_empty() {
            format!("{MAIN_URL}/recently-updated?page={page}")
        } else {
            let base = if req.data.starts_with("http") {
                req.data.clone()
            } else {
                format!("{MAIN_URL}/{}", req.data.trim_start_matches('/'))
            };
            if base.ends_with('=') {
                format!("{base}{page}")
            } else if base.contains('?') {
                format!("{base}&page={page}")
            } else {
                format!("{base}?page={page}")
            }
        };
        let d_low = req.data.to_ascii_lowercase();
        let default_type = if d_low.contains("movie") {
            "AnimeMovie"
        } else if d_low.contains("ova") || d_low.contains("ona") || d_low.contains("special") {
            "OVA"
        } else {
            "Anime"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Recently Updated".into()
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
        let url = format!("{MAIN_URL}/search?keyword={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, ".anisc-detail > .film-name, h2.film-name", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, ".anisc-poster img, #ani_detail div.film-poster img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.film-description div, div.film-description", None);

        let anime_id = select_first(&html, "#wrapper", Some("data-id"))
            .or_else(|| url.trim_end_matches('/').rsplit('-').next().map(str::to_string))
            .unwrap_or_default();

        let mut episodes = Vec::new();
        if !anime_id.is_empty() {
            if let Ok(ep_resp) =
                host::http_get(&format!("{MAIN_URL}/api/theme/episode/list/{anime_id}"))
            {
                let ep_html = serde_json::from_str::<Value>(&ep_resp)
                    .ok()
                    .and_then(|v| v.get("html").and_then(|h| h.as_str()).map(str::to_string))
                    .unwrap_or(ep_resp);
                for (idx, ep_block) in extract_blocks(&ep_html, "a", Some("ep-item"))
                    .into_iter()
                    .enumerate()
                {
                    let ep_id = select_first(ep_block, "a", Some("data-id")).unwrap_or_default();
                    let ep_num = select_first(ep_block, "a", Some("data-number"))
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or((idx + 1) as u32);
                    let ep_name = select_first(ep_block, "a", Some("title"))
                        .or_else(|| select_first(ep_block, ".ep-name", None));
                    if !ep_id.is_empty() {
                        episodes.push(Episode {
                            data: ep_id,
                            name: ep_name,
                            season: Some(1),
                            episode: Some(ep_num),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        let info_text = select_all(&html, ".anisc-info .name, .film-stats .item, span.item", None)
            .join(" ")
            .to_ascii_lowercase();
        let tv_type = if info_text.contains("movie") {
            "AnimeMovie"
        } else if info_text.contains("ova") || info_text.contains("ona") || info_text.contains("special") {
            "OVA"
        } else {
            "Anime"
        };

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
        let ep_id = data.trim();
        let resp = host::http_get(&format!(
            "{MAIN_URL}/api/theme/episode/servers?episodeId={ep_id}"
        ))?;
        let mut links = Vec::new();
        if let Ok(val) = serde_json::from_str::<Value>(&resp) {
            if let Some(arr) = val.get("sources").and_then(|v| v.as_array()) {
                for s in arr {
                    if let Some(u) = s.get("url").or_else(|| s.get("file")).and_then(|v| v.as_str()) {
                        links.push(ExtractorLink {
                            source: NAME.into(),
                            name: "HiAnime".into(),
                            url: u.into(),
                            referer: format!("{MAIN_URL}/"),
                            quality: 1080,
                            is_m3u8: u.contains(".m3u8"),
                            ..Default::default()
                        });
                    }
                }
            }
            if let Some(link) = val.get("link").and_then(|v| v.as_str()) {
                if link.starts_with("http") {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "HiAnime".into(),
                        url: link.into(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 1080,
                        is_m3u8: link.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
            if let Some(servers_html) = val.get("html").and_then(|v| v.as_str()) {
                for hash in select_all(servers_html, "[data-hash]", Some("data-hash")) {
                    let Ok(url) = host::base64_decode(&hash) else { continue };
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "HiAnime".into(),
                        url,
                        referer: format!("{MAIN_URL}/"),
                        quality: 1080,
                        ..Default::default()
                    });
                }
                for server_id in select_all(servers_html, "[data-id]", Some("data-id")) {
                    if server_id.trim().is_empty() {
                        continue;
                    }
                    if let Ok(src_resp) = host::http_get(&format!(
                        "{MAIN_URL}/api/theme/episode/sources?id={}",
                        server_id.trim()
                    )) {
                        if let Ok(src_val) = serde_json::from_str::<Value>(&src_resp) {
                            if let Some(link) = src_val.get("link").and_then(|v| v.as_str()) {
                                if link.starts_with("http") {
                                    links.push(ExtractorLink {
                                        source: NAME.into(),
                                        name: "HiAnime".into(),
                                        url: link.into(),
                                        referer: format!("{MAIN_URL}/"),
                                        quality: 1080,
                                        is_m3u8: link.contains(".m3u8"),
                                        ..Default::default()
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(HiAnime);
