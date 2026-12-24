use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://toonhub4u.co";
const NAME: &str = "ToonHub4u";

#[derive(Default)]
pub struct ToonHub;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "li", Some("post-item"))
        .into_iter()
        .filter_map(|card| {
            let raw_title = select_first(card, "a", None)?;
            let title = raw_title
                .split('[')
                .next()
                .unwrap_or(&raw_title)
                .trim()
                .to_string();
            if title.is_empty() {
                return None;
            }
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "a img", Some("data-src"))
                .or_else(|| select_first(card, "a img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = detect_tv_type(&raw_title, &href, default_type);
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

fn extract_episode_num(text: &str) -> Option<u32> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find("episode")?;
    let rest = lower[idx + 7..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn resolve_link(url: &str) -> Vec<ExtractorLink> {
    let lower = url.to_ascii_lowercase();
    if lower.contains(".mp4") || lower.contains(".m3u8") || lower.contains(".mkv") {
        return vec![ExtractorLink {
            source: NAME.into(),
            name: NAME.into(),
            url: url.into(),
            referer: format!("{MAIN_URL}/"),
            quality: 720,
            is_m3u8: lower.contains(".m3u8"),
            ..Default::default()
        }];
    }
    let Ok(html) = host::http_get(url) else {
        return vec![];
    };
    let mut out = Vec::new();
    let candidate = og_meta(&html, "og:video:url")
        .or_else(|| select_first(&html, "video source", Some("src")))
        .or_else(|| select_first(&html, "source", Some("src")))
        .or_else(|| between(&html, "file:\"", "\"").map(str::to_string))
        .or_else(|| between(&html, "file: \"", "\"").map(str::to_string));
    if let Some(c) = candidate {
        let fixed = fix_url(url, &c);
        out.push(ExtractorLink {
            source: NAME.into(),
            name: NAME.into(),
            url: fixed.clone(),
            referer: url.into(),
            quality: 720,
            is_m3u8: fixed.to_ascii_lowercase().contains(".m3u8"),
            ..Default::default()
        });
    } else if let Some(iframe) = select_first(&html, "iframe", Some("src")) {
        let fixed = fix_url(url, &iframe);
        if fixed != url {
            if let Ok(inner) = host::http_get(&fixed) {
                if let Some(m) = og_meta(&inner, "og:video:url")
                    .or_else(|| select_first(&inner, "video source", Some("src")))
                    .or_else(|| between(&inner, "file:\"", "\"").map(str::to_string))
                {
                    let m_fixed = fix_url(&fixed, &m);
                    out.push(ExtractorLink {
                        source: NAME.into(),
                        name: NAME.into(),
                        url: m_fixed.clone(),
                        referer: fixed,
                        quality: 720,
                        is_m3u8: m_fixed.to_ascii_lowercase().contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
    }
    out
}

impl Provider for ToonHub {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec![
                "Anime".into(),
                "Cartoon".into(),
                "Movie".into(),
                "TvSeries".into(),
            ],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Anime Series".into(),
                    data: "category/anime/anime-series".into(),
                    horizontal_images: true,
                },
                MainPageRequest {
                    name: "Anime Movies".into(),
                    data: "category/anime/anime-movies".into(),
                    horizontal_images: true,
                },
                MainPageRequest {
                    name: "Cartoon Series".into(),
                    data: "category/cartoon/cartoon-series".into(),
                    horizontal_images: true,
                },
                MainPageRequest {
                    name: "Cartoon Movies".into(),
                    data: "category/cartoon/cartoon-movies".into(),
                    horizontal_images: true,
                },
                MainPageRequest {
                    name: "Latest Anime".into(),
                    data: "category/anime".into(),
                    horizontal_images: true,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "category/anime/anime-series"
        } else {
            req.data.trim_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{path}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let default_type = if path.contains("movie") {
            "Movie"
        } else if path.contains("cartoon") {
            "Cartoon"
        } else {
            "Anime"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Anime Series".into()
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
        let url = format!("{MAIN_URL}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let raw_title = og_meta(&html, "og:title")
            .or_else(|| select_first(&html, "h1", None))
            .unwrap_or_else(|| "Untitled".into());
        let title = raw_title
            .split('[')
            .next()
            .unwrap_or(&raw_title)
            .trim()
            .to_string();
        let poster = select_first(&html, "p:nth-child(3) > img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");

        let mut episodes = Vec::new();
        let mut current_season = parse_season_number(&raw_title).unwrap_or(1);
        let paragraphs = extract_blocks(&html, "p", None);
        for (i, p) in paragraphs.iter().enumerate() {
            if let Some(s) = parse_season_number(p) {
                if extract_episode_num(p).is_none() {
                    current_season = s;
                }
            }
            if let Some(ep_num) = extract_episode_num(p) {
                let s_num = parse_season_number(p).unwrap_or(current_season);
                let mut links = select_all(p, "a[href]", Some("href"));
                if links.is_empty() {
                    if let Some(next_p) = paragraphs.get(i + 1) {
                        links = select_all(next_p, "a[href]", Some("href"));
                    }
                }
                if !links.is_empty() {
                    let data = serde_json::to_string(&links).unwrap_or_default();
                    episodes.push(Episode {
                        data,
                        name: Some(format!("S{s_num:02}E{ep_num:02}")),
                        season: Some(s_num),
                        episode: Some(ep_num),
                        ..Default::default()
                    });
                }
            }
        }
        if episodes.is_empty() {
            episodes = extract_wp_series_episodes(&html, MAIN_URL, &[]);
        } else {
            sort_and_dedup_episodes(&mut episodes);
        }

        let tv_type = if episodes.is_empty() {
            let movie_links = select_all(&html, "div.mks_toggle_content a", Some("href"));
            if !movie_links.is_empty() {
                let data = serde_json::to_string(&movie_links).unwrap_or_default();
                episodes.push(Episode {
                    data,
                    name: Some(title.clone()),
                    season: Some(1),
                    episode: Some(1),
                    ..Default::default()
                });
            }
            "Movie".to_string()
        } else {
            detect_tv_type(&raw_title, url, "Anime")
        };

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type,
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let urls: Vec<String> = if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(data) {
            arr.into_iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        } else {
            vec![data.to_string()]
        };

        let mut links = Vec::new();
        for u in urls {
            links.extend(resolve_link(&fix_url(MAIN_URL, &u)));
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(ToonHub);
