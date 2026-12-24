use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://vegamoviez.im";
const NAME: &str = "VegaMovies";

#[derive(Default)]
pub struct VegaMovies;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let mut cards = extract_blocks(html, "article", None);
    if cards.is_empty() {
        let grid = between(html, "movies-grid", "</div>").unwrap_or(html);
        cards = extract_blocks(grid, "a", None);
    }
    cards
        .into_iter()
        .filter_map(|card| {
            let href = select_first(card, "a", Some("href"))?;
            let title = select_first(card, "a", Some("title"))
                .or_else(|| select_first(card, "h3, h2", None))
                .or_else(|| select_first(card, "img", Some("alt")))?;
            let poster = select_first(card, "img", Some("data-src"))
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
    lower.contains(".mkv") || lower.contains(".mp4") || lower.contains(".m3u8")
}

impl Provider for VegaMovies {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Home".into(),
                    data: "".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Bollywood".into(),
                    data: "category/bollywood-movies/page/%d/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hollywood".into(),
                    data: "category/hollywood-movies/page/%d/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Web Series".into(),
                    data: "category/web-series/page/%d/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Dual Audio".into(),
                    data: "category/dual-audio-movies/page/%d/".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "category/anime/page/%d/".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            if page <= 1 {
                "/".to_string()
            } else {
                format!("/page/{page}/")
            }
        } else if req.data.contains("%d") {
            req.data.replace("%d", &page.to_string())
        } else {
            let trimmed = req.data.trim_matches('/');
            if page <= 1 {
                format!("/{trimmed}/")
            } else {
                format!("/{trimmed}/page/{page}/")
            }
        };
        let url = fix_url(MAIN_URL, &path);
        let html = host::http_get(&url)?;
        let default_type = if req.data.contains("series") {
            "TvSeries"
        } else if req.data.contains("anime") {
            "Anime"
        } else {
            "Movie"
        };
        let list = parse_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Home".into()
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
        let url = format!(
            "{MAIN_URL}/ts-search.php?q={}&query_by=post_title&per_page=18&page={}",
            url_encode(query),
            page.max(1)
        );
        Ok(typesense_cards(&host::http_get(&url)?, MAIN_URL, NAME))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.entry-title, h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "p > img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let (tv_type, mut episodes) =
            wp_type_and_episodes(&title, url, &html, MAIN_URL, &["vcloud", "gdirect", "fastdl"]);

        if episodes.is_empty() {
            let mut links = Vec::new();
            for href in select_all(&html, "p > a[href]", Some("href")) {
                let full = fix_url(MAIN_URL, &href);
                if full.is_empty() || links.contains(&full) {
                    continue;
                }
                let lower = full.to_ascii_lowercase();
                if lower.contains("vcloud")
                    || lower.contains("nexdrive")
                    || lower.contains("gdirect")
                    || lower.contains("hubcloud")
                    || lower.contains("fastdl")
                    || is_direct_media(&lower)
                {
                    links.push(full);
                }
            }
            let data = if links.is_empty() {
                url.to_string()
            } else {
                serde_json::to_string(&links).unwrap_or_else(|_| url.to_string())
            };
            episodes.push(Episode {
                data,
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
        for item in parse_link_data(data) {
            if is_direct_media(&item) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: item.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: item.to_ascii_lowercase().contains(".m3u8"),
                    ..Default::default()
                });
                continue;
            }
            if !item.starts_with(MAIN_URL) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: item,
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    ..Default::default()
                });
                continue;
            }
            let Ok(html) = host::http_get(&item) else { continue; };
            if let Some(m) = og_meta(&html, "og:video:url")
                .or_else(|| select_first(&html, "video source", Some("src")))
                .or_else(|| between(&html, "file:\"", "\"").map(str::to_string))
            {
                let fixed = fix_url(&item, &m);
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: fixed.clone(),
                    referer: item.clone(),
                    quality: 1080,
                    is_m3u8: fixed.to_ascii_lowercase().contains(".m3u8"),
                    ..Default::default()
                });
            }
            for href in select_all(&html, "a[href]", Some("href")) {
                let full = fix_url(&item, &href);
                if is_direct_media(&full) || full.contains("workers.dev") || full.contains("pixeldrain") {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "Direct".into(),
                        url: full.clone(),
                        referer: item.clone(),
                        quality: 1080,
                        is_m3u8: full.to_ascii_lowercase().contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(VegaMovies);
