use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://dorabash.in";
const NAME: &str = "DoraBash";

#[derive(Default)]
pub struct DoraBash;

fn get_img(card: &str, sel: &str) -> Option<String> {
    select_first(card, sel, Some("data-src"))
        .or_else(|| select_first(card, sel, Some("data-lazy-src")))
        .or_else(|| {
            select_first(card, sel, Some("srcset"))
                .and_then(|s| s.split_whitespace().next().map(str::to_string))
        })
        .or_else(|| select_first(card, sel, Some("src")))
        .map(|p| fix_url(MAIN_URL, &p))
}

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3 a", Some("title"))
                .or_else(|| select_first(card, "h3 a", None))?;
            let href = fix_url(MAIN_URL, &select_first(card, "h3 > a", Some("href"))?);
            let poster = get_img(card, "img");
            let text = select_first(card, ".", None).unwrap_or_default();
            let lower = format!("{title} {href} {text}").to_ascii_lowercase();
            let tv_type = if lower.contains("movie") {
                "AnimeMovie"
            } else if lower.contains("cartoon") {
                "Cartoon"
            } else {
                default_type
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

impl Provider for DoraBash {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["AnimeMovie".into(), "Anime".into(), "Cartoon".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Seasons".into(), data: "anime-type/tv".into(), horizontal_images: false },
                MainPageRequest { name: "Movies".into(), data: "anime-type/movie".into(), horizontal_images: false },
                MainPageRequest { name: "Latest".into(), data: "anime".into(), horizontal_images: false },
                MainPageRequest { name: "Cartoons".into(), data: "anime-type/cartoon".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "anime-type/tv"
        } else {
            req.data.trim_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{path}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let default_type = if path.contains("movie") {
            "AnimeMovie"
        } else if path.contains("cartoon") {
            "Cartoon"
        } else {
            "Anime"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Seasons".into()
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
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let mut html = host::http_get(url)?;
        // If homepage linked to an episode page, follow div.anime-data h4 a to the series page
        let mut target_url = url.to_string();
        if !html.contains("seasonContent") {
            if let Some(series_href) = select_first(&html, "div.anime-data h4 a", Some("href")) {
                let resolved = fix_url(MAIN_URL, &series_href);
                if !resolved.is_empty() && resolved != target_url {
                    if let Ok(series_html) = host::http_get(&resolved) {
                        html = series_html;
                        target_url = resolved;
                    }
                }
            }
        }

        let title = og_meta(&html, "og:title")
            .map(|t| t.rsplit_once('-').map(|(a, _)| a.trim().to_string()).unwrap_or(t))
            .or_else(|| select_first(&html, "h1", None))
            .unwrap_or_else(|| "Untitled".into());
        let poster = get_img(&html, "div.relative img")
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.mb-6 > section > p:nth-child(1)", None);
        let meta_sel = "div.flex.flex-wrap.justify-center.lg\\:justify-start.gap-1.lg\\:gap-2.mb-4.text-sm.font-semibold";
        let type_str = select_first(&html, &format!("{meta_sel} span:nth-child(2)"), None)
            .unwrap_or_default();
        let year = select_first(&html, &format!("{meta_sel} span:nth-child(4)"), None)
            .and_then(|s| s.trim().parse::<i32>().ok());

        let is_movie = type_str.to_ascii_lowercase().contains("movie");
        if is_movie {
            let watch_url = target_url.replace("series", "watch");
            return Ok(with_details(LoadResponse {
                name: title.clone(),
                url: target_url,
                api_name: NAME.into(),
                tv_type: "AnimeMovie".into(),
                plot,
                poster_url: poster,
                year,
                episodes: vec![Episode {
                    data: watch_url,
                    name: Some(title),
                    season: Some(1),
                    episode: Some(1),
                    ..Default::default()
                }],
                ..Default::default()
            }));
        }

        let mut episodes = Vec::new();
        if let Some(season_id) = select_first(&html, "#seasonContent", Some("data-season")) {
            let ep_api = format!(
                "{MAIN_URL}/wp-admin/admin-ajax.php?action=get_episodes&anime_id={season_id}&page=1&order=desc"
            );
            if let Ok(ep_json) = host::http_get(&ep_api) {
                if let Ok(val) = serde_json::from_str::<Value>(&ep_json) {
                    if let Some(arr) = val
                        .get("data")
                        .and_then(|d| d.get("episodes"))
                        .and_then(|e| e.as_array())
                    {
                        for ep in arr {
                            let Some(ep_url) = ep.get("url").and_then(|v| v.as_str()) else {
                                continue;
                            };
                            let ep_title = ep
                                .get("title")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.is_empty())
                                .map(str::to_string);
                            let ep_num = ep
                                .get("number")
                                .and_then(|v| v.as_str())
                                .and_then(|s| s.trim().parse::<u32>().ok())
                                .or_else(|| {
                                    ep.get("number").and_then(|v| v.as_u64()).map(|n| n as u32)
                                });
                            episodes.push(Episode {
                                data: fix_url(MAIN_URL, ep_url),
                                name: ep_title,
                                season: Some(1),
                                episode: ep_num,
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }

        sort_and_dedup_episodes(&mut episodes);
        let tv_type = if type_str.to_ascii_lowercase().contains("cartoon") {
            "Cartoon"
        } else {
            "Anime"
        };

        Ok(with_details(LoadResponse {
            name: title,
            url: target_url,
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for container in extract_blocks(&html, "div", Some("player-selection")) {
            let kind = if container.contains("player-dub") {
                "DUB"
            } else if container.contains("player-sub") {
                "SUB"
            } else {
                continue;
            };
            for span in extract_blocks(container, "span", Some("data-embed-id")) {
                let Some(raw) = select_first(span, "span", Some("data-embed-id")) else {
                    continue;
                };
                let Some((b64_name, b64_url)) = raw.split_once(':') else {
                    continue;
                };
                let server_name = host::base64_decode(b64_name)
                    .unwrap_or_default()
                    .replace(kind, "")
                    .trim()
                    .to_string();
                let Ok(embed_url) = host::base64_decode(b64_url) else {
                    continue;
                };
                let embed_url = embed_url.trim().to_string();
                if embed_url.is_empty() {
                    continue;
                }
                let label = if server_name.is_empty() {
                    kind.to_string()
                } else {
                    format!("{server_name} {kind}")
                };
                let is_m3u8 = embed_url.contains(".m3u8");
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: label,
                    url: embed_url.clone(),
                    referer: embed_url,
                    quality: 1080,
                    is_m3u8,
                    ..Default::default()
                });
            }
        }
        Ok(label_links(links))
    }
}

export_provider!(DoraBash);
