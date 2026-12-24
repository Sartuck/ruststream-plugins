use std::collections::HashSet;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://coflix.esq";
const NAME: &str = "Coflix";

#[derive(Default)]
pub struct Coflix;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("md-manga-card"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "p.md-manga-card-name", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "a > img", Some("src"))
                .map(|p| fix_url(MAIN_URL, &p));
            let quality = select_first(card, "span.md-card-badge.quality", None);
            let tv_type = if href.contains("/animes/") {
                "Anime"
            } else if href.contains("/doramas/") {
                "AsianDrama"
            } else if href.contains("/series/") {
                "TvSeries"
            } else if href.contains("/films/") {
                "Movie"
            } else {
                default_type
            };
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                quality,
                ..Default::default()
            })
        })
        .collect()
}

fn extract_cf_servers(html: &str) -> Vec<String> {
    let token = between(html, "cfPlayerToken", ";")
        .and_then(|s| between(s, "\"", "\""));
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = html;
    while let Some(idx) = rest.find("cfServers") {
        rest = &rest[idx + "cfServers".len()..];
        let Some(start) = rest.find('[') else { break };
        let Some(end) = rest[start..].find(']') else { break };
        let json_arr = &rest[start..start + end + 1];
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(json_arr) {
            for item in arr {
                let Some(embed) = item.get("embed_url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let mut u = fix_url(MAIN_URL, embed);
                if !u.contains("lecteurvideo.com") {
                    if let Some(t) = token {
                        let sep = if u.contains('?') { '&' } else { '?' };
                        u = format!("{u}{sep}t={t}");
                    }
                }
                if seen.insert(u.clone()) {
                    urls.push(u);
                }
            }
        }
    }
    urls
}

impl Provider for Coflix {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "fr".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into(), "AsianDrama".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Films".into(), data: "films".into(), horizontal_images: false },
                MainPageRequest { name: "Séries".into(), data: "series".into(), horizontal_images: false },
                MainPageRequest { name: "Animés".into(), data: "animes".into(), horizontal_images: false },
                MainPageRequest { name: "Doramas".into(), data: "doramas".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "films"
        } else {
            req.data.trim_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{data}")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}/")
        };
        let default_type = if data.contains("animes") {
            "Anime"
        } else if data.contains("doramas") {
            "AsianDrama"
        } else if data.contains("series") {
            "TvSeries"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Films".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/recherche/?s={}&paged={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.cf-movie-title", None)
            .or_else(|| select_first(&html, "h1", None))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "div.cf-movie-cover-wrap a", Some("href"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.cf-synopsis-text p", None)
            .or_else(|| og_meta(&html, "og:description"));

        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let tv_type = if url.contains("/animes/") {
            "Anime"
        } else if url.contains("/doramas/") {
            "AsianDrama"
        } else if url.contains("/series/") {
            "TvSeries"
        } else {
            "Movie"
        };
        let mut episodes = Vec::new();
        for (idx, href) in select_all(&html, "a[href]", Some("href")).into_iter().enumerate() {
            if href.contains("/episode") || href.contains("-episode-") {
                let full = fix_url(MAIN_URL, &href);
                let (s, e) = parse_season_episode(&full);
                let s_num = s.unwrap_or(1);
                let e_num = e.unwrap_or((idx + 1) as u32);
                episodes.push(Episode {
                    data: full,
                    name: Some(format!("S{s_num:02}E{e_num:02}")),
                    season: Some(s_num),
                    episode: Some(e_num),
                    ..Default::default()
                });
            }
        }
        sort_and_dedup_episodes(&mut episodes);
        if episodes.is_empty() {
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
        for u in extract_cf_servers(&html) {
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url: u.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 1080,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            });
        }
        if links.is_empty() {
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
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Coflix);
