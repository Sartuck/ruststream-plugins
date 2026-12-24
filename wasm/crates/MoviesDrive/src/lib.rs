use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://new7.moviesdrive.cyou";
const NAME: &str = "MoviesDrive";

#[derive(Default)]
pub struct MoviesDrive;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", None)
        .into_iter()
        .filter_map(|card| {
            let href = fix_url(MAIN_URL, &select_first(card, ".", Some("href"))?);
            let title = select_first(card, "p", None)
                .or_else(|| select_first(card, "img", Some("alt")))?;
            let poster = select_first(card, "img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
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

impl Provider for MoviesDrive {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["TvSeries".into(), "Movie".into(), "AsianDrama".into(), "Anime".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest".into(),
                    data: "".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Bollywood".into(),
                    data: "category/bollywood".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hollywood".into(),
                    data: "category/hollywood".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "South Indian".into(),
                    data: "category/south".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Web Series".into(),
                    data: "category/web-series".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "category/anime".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "K-Drama".into(),
                    data: "category/k-drama".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "" } else { req.data.trim_matches('/') };
        let url = if path.is_empty() {
            format!("{MAIN_URL}/page/{page}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let default_type = if path.contains("web-series") || path.contains("series") {
            "TvSeries"
        } else if path.contains("anime") {
            "Anime"
        } else if path.contains("k-drama") {
            "AsianDrama"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest".into() } else { req.name },
                list: parse_cards(&html, default_type),
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search.php?q={}&page={}", url_encode(query), page.max(1));
        Ok(typesense_cards(&host::http_get(&url)?, MAIN_URL, NAME))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1, title", None).unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "main > p > img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let (tv_type, mut episodes) =
            wp_type_and_episodes(&title, url, &html, MAIN_URL, &["mdrive", "moviesdrive"]);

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
            tv_type,
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let mut links = Vec::new();
        if data.trim_start().starts_with('[') {
            for u in parse_link_data(data) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Download/Stream".into(),
                    url: u.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: u.contains(".m3u8"),
                    ..Default::default()
                });
            }
            return Ok(resolve_links_list(links, MAIN_URL));
        }

        let html = host::http_get(data)?;
        for href in select_all(&html, "h5 a[href*=\"/archive/\"], a[href*=\"mdrive\"], a[href*=\"gdflix\"], a[href*=\"hubcloud\"]", Some("href")) {
            let u = fix_url(MAIN_URL, &href);
            if u.is_empty() || u == data { continue; }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Download/Stream".into(),
                url: u.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 1080,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(MoviesDrive);
