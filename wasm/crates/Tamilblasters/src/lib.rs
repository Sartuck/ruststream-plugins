use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://www.1tamilblasters.shop";
const NAME: &str = "Tamilblasters";

#[derive(Default)]
pub struct Tamilblasters;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let mut cards = extract_blocks(html, "article", Some("post-card"));
    if cards.is_empty() {
        cards = extract_blocks(html, "div", Some("article-content-col"));
    }
    if cards.is_empty() {
        cards = extract_blocks(html, "article", None);
    }
    cards
        .into_iter()
        .filter_map(|card| {
            let href = select_first(card, "h2 > a, h3 > a", Some("href"))
                .or_else(|| select_first(card, "a[href]", Some("href")))?;
            let title = select_first(card, "h2 > a, h3 > a", None)
                .or_else(|| select_first(card, "a[aria-label]", Some("aria-label")))
                .or_else(|| select_first(card, "img", Some("alt")))?;
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("data-lazy-src")))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let full_url = fix_url(MAIN_URL, &href);
            let tv_type = detect_tv_type(&title, &full_url, default_type);
            let year = extract_year(&title);
            let quality = extract_quality(&title);
            Some(SearchResponse {
                name: title,
                url: full_url,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                quality,
                year,
            })
        })
        .collect()
}

fn is_direct_media(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains(".mkv")
        || lower.contains(".mp4")
        || lower.contains(".avi")
        || lower.contains(".webm")
        || lower.contains(".m3u8")
}

fn extract_media_from_iframe(iframe_url: &str, referer: &str) -> Option<ExtractorLink> {
    if is_direct_media(iframe_url) {
        return Some(ExtractorLink {
            source: NAME.into(),
            name: NAME.into(),
            url: iframe_url.into(),
            referer: referer.into(),
            quality: 720,
            is_m3u8: iframe_url.to_ascii_lowercase().contains(".m3u8"),
            ..Default::default()
        });
    }
    let html = host::http_get(iframe_url).ok()?;
    let media = og_meta(&html, "og:video:url")
        .or_else(|| select_first(&html, "video source", Some("src")))
        .or_else(|| select_first(&html, "source", Some("src")))
        .or_else(|| between(&html, "file:\"", "\"").map(str::to_string))
        .or_else(|| between(&html, "file: \"", "\"").map(str::to_string))
        .or_else(|| between(&html, "file:'", "'").map(str::to_string))?;
    let fixed = fix_url(iframe_url, &media);
    Some(ExtractorLink {
        source: NAME.into(),
        name: NAME.into(),
        url: fixed.clone(),
        referer: iframe_url.into(),
        quality: 720,
        is_m3u8: fixed.to_ascii_lowercase().contains(".m3u8"),
        ..Default::default()
    })
}

impl Provider for Tamilblasters {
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
                    data: "".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Tamil Movies".into(),
                    data: "category/tamil-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Tamil Dubbed".into(),
                    data: "category/tamil-dubbed-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Web Series".into(),
                    data: "category/web-series".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Malayalam".into(),
                    data: "category/malayalam-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Telugu".into(),
                    data: "category/telugu-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hindi".into(),
                    data: "category/hindi-movies".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = req.data.trim_matches('/');
        let url = if path.is_empty() {
            if page <= 1 {
                MAIN_URL.to_string()
            } else {
                format!("{MAIN_URL}/page/{page}/")
            }
        } else if page <= 1 {
            format!("{MAIN_URL}/{path}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let default_type = if path.contains("series") { "TvSeries" } else { "Movie" };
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
        let encoded = url_encode(query.trim()).replace('+', "%20");
        let url = format!("{MAIN_URL}/search/{encoded}/");
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.entry-title, h1.title, h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "div.entry-content img, .wp-block-image img", Some("data-src")))
            .or_else(|| select_first(&html, "div.entry-content img, .wp-block-image img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description")
            .or_else(|| select_first(&html, "div.entry-content p, article p", None));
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
        let mut links = Vec::new();
        if data.trim_start().starts_with('[') {
            for full in parse_link_data(data) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Direct".into(),
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: full.to_ascii_lowercase().contains(".m3u8"),
                    ..Default::default()
                });
            }
            return Ok(resolve_links_list(links, MAIN_URL));
        }

        let html = host::http_get(data)?;
        let mut seen = Vec::new();

        for iframe in select_all(&html, "iframe", Some("src"))
            .into_iter()
            .chain(select_all(&html, "iframe", Some("SRC")))
        {
            let full = fix_url(MAIN_URL, &iframe);
            if full.is_empty() || seen.contains(&full) {
                continue;
            }
            seen.push(full.clone());
            if let Some(link) = extract_media_from_iframe(&full, data) {
                links.push(link);
            }
        }

        for href in select_all(&html, "a.download-btn[href], div.entry-content a[href]", Some("href")) {
            let full = fix_url(MAIN_URL, &href);
            if full.is_empty() || seen.contains(&full) || !is_direct_media(&full) {
                continue;
            }
            seen.push(full.clone());
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Direct".into(),
                url: full.clone(),
                referer: data.into(),
                quality: 1080,
                is_m3u8: full.to_ascii_lowercase().contains(".m3u8"),
                ..Default::default()
            });
        }

        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Tamilblasters);
