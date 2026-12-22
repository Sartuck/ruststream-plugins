use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://hindmoviez.icu";
const NAME: &str = "Hindmoviez";

#[derive(Default)]
pub struct Hindmoviez;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h2.entry-title a", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "header.entry-header img, img", Some("data-src"))
                .or_else(|| select_first(card, "header.entry-header img, img", Some("src")))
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

impl Provider for Hindmoviez {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "HomePage".into(),
                    data: "".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Bollywood".into(),
                    data: "category/bollywood-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hollywood".into(),
                    data: "category/hollywood-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Dual Audio".into(),
                    data: "category/dual-audio-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "South Indian".into(),
                    data: "category/south-indian-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Web Series".into(),
                    data: "category/web-series".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = req.data.trim_matches('/');
        let url = match (path.is_empty(), page <= 1) {
            (true, true) => format!("{MAIN_URL}/"),
            (true, false) => format!("{MAIN_URL}/page/{page}"),
            (false, true) => format!("{MAIN_URL}/{path}"),
            (false, false) => format!("{MAIN_URL}/{path}/page/{page}"),
        };
        let default_type = if path.contains("web-series") || path.contains("series") {
            "TvSeries"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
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
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/page/{page}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.entry-title, h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "header.entry-header img, img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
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
            for u in parse_link_data(data) {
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
            return Ok(resolve_links_list(links, MAIN_URL));
        }

        let html = host::http_get(data)?;
        for href in select_all(&html, "a.btn, a.button", Some("href")) {
            let full = fix_url(MAIN_URL, &href);
            if full.starts_with("http") {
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

export_provider!(Hindmoviez);
