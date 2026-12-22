use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://4khdhub.dad";
const NAME: &str = "4K HDHUB";

#[derive(Default)]
pub struct FourKHDHub;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let grid = select_first(html, "div.card-grid", None).unwrap_or_default();
    let _ = grid;
    extract_blocks(html, "a", Some("movie-card"))
        .into_iter()
        .chain(extract_blocks(html, "a", Some("card")))
        .filter_map(|card| {
            let title = select_first(card, "h3", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src"))
                .or_else(|| select_first(card, "img", Some("data-src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let quality = select_first(card, "span.movie-card-format", None)
                .or_else(|| extract_quality(&title));
            let tv_type = detect_tv_type(&title, &href, default_type);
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

impl Provider for FourKHDHub {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest".into(),
                    data: "".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "category/movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Web Series".into(),
                    data: "category/web-series".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "4K Movies".into(),
                    data: "category/4k-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "category/anime".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = req.data.trim_matches('/');
        let url = if path.is_empty() {
            format!("{MAIN_URL}/page/{page}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let default_type = if path.contains("web-series") || path.contains("series") {
            "TvSeries"
        } else if path.contains("anime") {
            "Anime"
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

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/?s={q}")
        } else {
            format!("{MAIN_URL}/page/{page}/?s={q}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "img.poster, div.poster img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let tv_type = detect_tv_type(&title, url, "Movie");

        let mut episodes = if tv_type != "Movie" {
            extract_wp_series_episodes(&html, MAIN_URL, &["hubdrive", "id="])
        } else {
            Vec::new()
        };

        if episodes.is_empty() {
            let mut links: Vec<String> = Vec::new();
            for href in select_all(
                &html,
                "a[href*=hubcloud], a[href*=hblinks], a[href*=hubdrive], a[href*=\"id=\"]",
                Some("href"),
            ) {
                let full = fix_url(MAIN_URL, &href);
                if !links.contains(&full) {
                    links.push(full);
                }
            }
            let data_json = serde_json::to_string(&links).unwrap_or_else(|_| "[]".into());
            episodes.push(Episode {
                data: data_json,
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
        let urls = parse_link_data(data);

        let mut links = Vec::new();
        for raw in urls.into_iter().take(8) {
            if raw.is_empty() {
                continue;
            }
            for media in resolve_embed_to_media(&raw, MAIN_URL, 4) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: media.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: media.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(links)
    }
}

export_provider!(FourKHDHub);
