use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://www.5movierulz.supplies";
const NAME: &str = "5movierulz";

#[derive(Default)]
pub struct Fivemovierulz;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("cont_display"))
        .into_iter()
        .filter_map(|card| {
            let raw_title = select_first(card, "a", Some("title"))
                .or_else(|| select_first(card, "a", None))?;
            let title = raw_title.split('(').next().unwrap_or(&raw_title).trim().to_string();
            if title.is_empty() {
                return None;
            }
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src"))
                .or_else(|| select_first(card, "img", Some("data-src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = detect_tv_type(&raw_title, &href, default_type);
            let year = extract_year(&raw_title);
            let quality = extract_quality(&raw_title);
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

impl Provider for Fivemovierulz {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "ta".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest".into(),
                    data: "category/featured/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Bollywood".into(),
                    data: "category/bollywood-movies-free/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hollywood".into(),
                    data: "category/hollywood-movies-2/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Telugu".into(),
                    data: "category/telugu-movies/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Tamil".into(),
                    data: "category/tamil-movies/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Malayalam".into(),
                    data: "category/malayalam-movies/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Kannada".into(),
                    data: "category/kannada-movies/page/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Web Series".into(),
                    data: "category/web-series/page/".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "category/featured/page/"
        } else {
            req.data.trim_start_matches('/')
        };
        let url = if path.ends_with('/') {
            format!("{MAIN_URL}/{path}{page}")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}")
        };
        let default_type = if path.contains("web-series") {
            "TvSeries"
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

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search_movies?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h2.entry-title", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, ".movie-poster-wrapper img, .entry-content img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.synopsis-section p", None)
            .or_else(|| og_meta(&html, "og:description"));
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let tv_type = detect_tv_type(&title, url, "Movie");

        let mut episodes = if tv_type != "Movie" {
            extract_wp_series_episodes(&html, MAIN_URL, &[])
        } else {
            Vec::new()
        };

        if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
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
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for href in select_all(&html, "a.stream-link-btn", Some("href")) {
            let u = fix_url(MAIN_URL, &href);
            if u.starts_with("http") {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: u.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 720,
                    is_m3u8: u.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        for u in select_all(&html, "iframe", Some("src")) {
            let full = fix_url(MAIN_URL, &u);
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
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Fivemovierulz);
