use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://tv14.lk21official.cc";
const SERIES_URL: &str = "https://tv1.layanfilem.my";
const SEARCH_URL: &str = "https://gudangvape.com";
const NAME: &str = "LayarKaca";

#[derive(Default)]
pub struct LayarKacaProvider;

fn parse_articles(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3, h1, .grid-title, .entry-title", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src"))
                .or_else(|| select_first(card, "img", Some("data-src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let is_series = select_first(card, "span.episode, .episode", None).is_some()
                || href.contains("/series");
            let tv_type = detect_tv_type(
                &title,
                &href,
                if is_series { "TvSeries" } else { "Movie" },
            );
            let quality = select_first(card, "div.quality, span.quality", None);
            let year = extract_year(&title);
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

impl Provider for LayarKacaProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "id".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "AsianDrama".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Film Terpopuler".into(),
                    data: "/populer/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Film Terbaru".into(),
                    data: "/latest/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Rating Tertinggi".into(),
                    data: "/top-movie-today/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Action".into(),
                    data: "/genre/action/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Drama".into(),
                    data: "/genre/drama/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Comedy".into(),
                    data: "/genre/comedy/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Horror".into(),
                    data: "/genre/horror/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Korea".into(),
                    data: "/country/korea/page/".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let raw_base = if req.data.is_empty() {
            "/populer/page/"
        } else {
            req.data.as_str()
        };
        let base = fix_url(MAIN_URL, raw_base);
        let url = if base.ends_with('/') {
            format!("{base}{page}")
        } else if base.ends_with("/page") {
            format!("{base}/{page}")
        } else {
            format!("{base}/page/{page}")
        };
        let html = host::http_get(&url)?;
        let list = parse_articles(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Film Terpopuler".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{SEARCH_URL}/search.php?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_articles(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.movie-info h1, h1.entry-title, h1", None)
            .unwrap_or_else(|| "LayarKaca".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "div.movie-info img, img.attachment-post-thumbnail", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.meta-info, div.entry-content, p.desc", None);

        let mut episodes = Vec::new();
        if let Some(season_json) = select_first(&html, "script#season-data", None) {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&season_json) {
                for (s_key, eps_val) in map {
                    let s_num = s_key.trim_start_matches('s').parse::<u32>().unwrap_or(1);
                    if let Some(arr) = eps_val.as_array() {
                        for (idx, ep) in arr.iter().enumerate() {
                            let Some(slug) = ep.get("slug").and_then(|v| v.as_str()) else { continue };
                            let e_num = ep
                                .get("episode_no")
                                .and_then(|v| v.as_u64())
                                .unwrap_or((idx + 1) as u64) as u32;
                            episodes.push(Episode {
                                data: fix_url(SERIES_URL, slug),
                                name: Some(format!("Episode {e_num}")),
                                season: Some(s_num),
                                episode: Some(e_num),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }
        if episodes.is_empty() {
            for (idx, href) in select_all(&html, "div.episode-list > a, ul.episode-list > li a, div.serial-wrapper a", Some("href")).into_iter().enumerate() {
                let full = fix_url(MAIN_URL, &href);
                let (s, e) = parse_season_episode(&full);
                episodes.push(Episode {
                    data: full,
                    name: Some(format!("S{:02}E{:02}", s.unwrap_or(1), e.unwrap_or((idx + 1) as u32))),
                    season: Some(s.unwrap_or(1)),
                    episode: Some(e.unwrap_or((idx + 1) as u32)),
                    ..Default::default()
                });
            }
        }

        let mut tv_type = detect_tv_type(&title, url, if episodes.is_empty() { "Movie" } else { "TvSeries" });
        if !episodes.is_empty() && tv_type == "Movie" {
            tv_type = "TvSeries".into();
        }
        if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        } else {
            sort_and_dedup_episodes(&mut episodes);
        }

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
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for attr in ["href", "data-url", "data-src"] {
            for raw in select_all(&html, &format!("ul#loadProviders a[{attr}], div.embed-container iframe, #player iframe, iframe"), Some(attr)) {
                if raw.is_empty() || raw.starts_with('#') || raw.starts_with("javascript:") {
                    continue;
                }
                let full = fix_url(MAIN_URL, &raw);
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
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

export_provider!(LayarKacaProvider);
