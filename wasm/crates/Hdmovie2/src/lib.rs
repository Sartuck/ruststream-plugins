use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;
use std::collections::HashMap;

const MAIN_URL: &str = "https://hdmovie2a.world";
const NAME: &str = "Hdmovie2";

#[derive(Default)]
pub struct Hdmovie2;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "div.data h3 a, h3 a, .title a", None)
                .or_else(|| select_first(card, "div.poster img, img", Some("alt")))?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "div.poster img, img", Some("data-wpfc-original-src"))
                .or_else(|| select_first(card, "div.poster img, img", Some("data-src")))
                .or_else(|| select_first(card, "div.poster img, img", Some("src")))
                .filter(|s| !s.contains(".gif"))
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

impl Provider for Hdmovie2 {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Movies".into(),
                    data: "movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "TV Shows".into(),
                    data: "tvshows".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Bollywood".into(),
                    data: "genre/bollywood".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hollywood".into(),
                    data: "genre/hollywood".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hindi Dubbed".into(),
                    data: "genre/hindi-dubbed".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "South Indian".into(),
                    data: "genre/south-indian".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "movies"
        } else {
            req.data.trim_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{path}")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}")
        };
        let default_type = if path.contains("tvshows") || path.contains("series") {
            "TvSeries"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Movies".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search/{}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.data > h1, h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "div.poster img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.wp-content p", None)
            .or_else(|| og_meta(&html, "og:description"));
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));

        let mut episodes = Vec::new();
        for season_block in extract_blocks(&html, "div", Some("se-c")) {
            let s_num = select_first(season_block, "span.se-t", None)
                .and_then(|t| t.trim().parse::<u32>().ok())
                .or_else(|| parse_season_number(season_block))
                .unwrap_or(1);
            for (idx, ep_html) in extract_blocks(season_block, "li", None).into_iter().enumerate() {
                let Some(href) = select_first(ep_html, "div.episodiotitle a", Some("href")) else {
                    continue;
                };
                let ep_name = select_first(ep_html, "div.episodiotitle a", None);
                let e_num = select_first(ep_html, "div.numerando", None)
                    .and_then(|n| n.split('-').nth(1).and_then(|s| s.trim().parse::<u32>().ok()))
                    .or_else(|| ep_name.as_deref().and_then(parse_episode_number))
                    .unwrap_or((idx + 1) as u32);
                episodes.push(Episode {
                    data: fix_url(MAIN_URL, &href),
                    name: ep_name,
                    season: Some(s_num),
                    episode: Some(e_num),
                    ..Default::default()
                });
            }
        }
        if episodes.is_empty() {
            for (idx, ep_html) in extract_blocks(&html, "li", None).into_iter().enumerate() {
                let Some(href) = select_first(ep_html, "div.episodiotitle a", Some("href")) else {
                    continue;
                };
                let ep_name = select_first(ep_html, "div.episodiotitle a", None);
                let (s, e) = parse_season_episode(&format!("{} {}", ep_name.as_deref().unwrap_or(""), href));
                episodes.push(Episode {
                    data: fix_url(MAIN_URL, &href),
                    name: ep_name,
                    season: Some(s.unwrap_or(1)),
                    episode: Some(e.unwrap_or((idx + 1) as u32)),
                    ..Default::default()
                });
            }
        }
        sort_and_dedup_episodes(&mut episodes);

        let tv_type = if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
            "Movie"
        } else {
            "TvSeries"
        };

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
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

        for src in select_all(&html, "div.embed iframe, div.playex iframe, iframe", Some("src")) {
            let full = fix_url(MAIN_URL, &src);
            if full.starts_with("http") {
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

        for href in select_all(&html, "li.dooplay_player_option a[data-source]", Some("data-source"))
            .into_iter()
            .chain(select_all(&html, "a[href*=\"hdm.im\"]", Some("href")))
        {
            if links.iter().any(|l: &ExtractorLink| l.url == href) {
                continue;
            }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Download/Stream".into(),
                is_m3u8: href.contains(".m3u8"),
                url: href,
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                ..Default::default()
            });
        }

        let mut headers = HashMap::new();
        headers.insert(
            "Content-Type".into(),
            "application/x-www-form-urlencoded".into(),
        );
        headers.insert("Referer".into(), data.into());

        for li in extract_blocks(&html, "li", Some("dooplay_player_option")) {
            let Some(post) = select_first(li, "li", Some("data-post")) else {
                continue;
            };
            let nume = select_first(li, "li", Some("data-nume")).unwrap_or_else(|| "1".into());
            let ptype = select_first(li, "li", Some("data-type")).unwrap_or_else(|| "movie".into());
            let body = format!("action=doo_player_ajax&post={post}&nume={nume}&type={ptype}");
            if let Ok(resp) = host::http_request(
                "POST",
                &format!("{MAIN_URL}/wp-admin/admin-ajax.php"),
                Some(headers.clone()),
                Some(&body),
            ) {
                if let Ok(val) = serde_json::from_str::<Value>(&resp) {
                    if let Some(embed) = val.get("embed_url").and_then(|v| v.as_str()) {
                        let embed_url = if embed.contains("<iframe") {
                            select_first(embed, "iframe", Some("src")).unwrap_or_default()
                        } else {
                            embed.to_string()
                        };
                        let full = fix_url(MAIN_URL, &embed_url);
                        if full.starts_with("http") {
                            links.push(ExtractorLink {
                                source: NAME.into(),
                                name: format!("Server {nume}"),
                                url: full.clone(),
                                referer: format!("{MAIN_URL}/"),
                                quality: 720,
                                is_m3u8: full.contains(".m3u8"),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }

        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Hdmovie2);
