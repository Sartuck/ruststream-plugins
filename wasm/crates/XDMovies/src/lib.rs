use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://huh.xdmovies.wtf";
const NAME: &str = "XD Movies";

#[derive(Default)]
pub struct XDMovies;

fn parse_grid(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let grid = between(html, "movie-grid", "</section>")
        .or_else(|| between(html, "movie-grid", "</div>"))
        .unwrap_or(html);
    extract_blocks(grid, "a", None)
        .into_iter()
        .filter_map(|card| {
            let href = select_first(card, "a", Some("href"))?;
            let title = select_first(card, "img", Some("alt"))
                .or_else(|| select_first(card, "h3, h2, .title", None))
                .or_else(|| select_first(card, "a", Some("title")))?;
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

impl Provider for XDMovies {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "HomePage".into(),
                    data: "Homepage".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Series".into(),
                    data: "series".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "anime".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let url = if req.data.is_empty() || req.data == "Homepage" {
            MAIN_URL.to_string()
        } else {
            let sep = if req.data.contains('?') { '&' } else { '?' };
            format!("{MAIN_URL}/{}{sep}page={page}", req.data.trim_start_matches('/'))
        };
        let html = host::http_get(&url)?;
        let default_type = if req.data.contains("series") {
            "TvSeries"
        } else if req.data.contains("anime") {
            "Anime"
        } else {
            "Movie"
        };
        let list = parse_grid(&html, default_type);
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

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!(
            "{MAIN_URL}/php/search_api.php?query={}&fuzzy=true",
            url_encode(query)
        );
        let body = host::http_get(&url)?;
        let Ok(val) = serde_json::from_str::<Value>(&body) else {
            return Ok(vec![]);
        };
        let arr = val
            .as_array()
            .or_else(|| val.get("results").and_then(|v| v.as_array()))
            .or_else(|| val.get("data").and_then(|v| v.as_array()));
        let Some(items) = arr else {
            return Ok(vec![]);
        };
        Ok(items
            .iter()
            .filter_map(|item| {
                let title = item
                    .get("title")
                    .or_else(|| item.get("name"))
                    .and_then(|v| v.as_str())?
                    .to_string();
                let raw_url = item
                    .get("url")
                    .or_else(|| item.get("path"))
                    .or_else(|| item.get("slug"))
                    .and_then(|v| v.as_str())?;
                let poster = item
                    .get("poster")
                    .or_else(|| item.get("image"))
                    .and_then(|v| v.as_str())
                    .map(|p| fix_url(MAIN_URL, p));
                let full_url = fix_url(MAIN_URL, raw_url);
                let api_type = item
                    .get("type")
                    .or_else(|| item.get("media_type"))
                    .or_else(|| item.get("category"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let default_type = if api_type.eq_ignore_ascii_case("anime") {
                    "Anime"
                } else if api_type.eq_ignore_ascii_case("tv")
                    || api_type.eq_ignore_ascii_case("series")
                    || api_type.eq_ignore_ascii_case("tvseries")
                {
                    "TvSeries"
                } else {
                    "Movie"
                };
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
            .collect())
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let (tv_type, mut episodes) =
            wp_type_and_episodes(&title, url, &html, MAIN_URL, &["hubcdn"]);

        if episodes.is_empty() {
            let mut links = Vec::new();
            for href in select_all(&html, "a[href]", Some("href")) {
                let full = fix_url(MAIN_URL, &href);
                if full.is_empty() || links.contains(&full) {
                    continue;
                }
                let lower = full.to_ascii_lowercase();
                if lower.contains("hubcloud")
                    || lower.contains("hubdrive")
                    || lower.contains("hubcdn")
                    || lower.contains("pixeldrain")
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
            let Ok(html) = host::http_get(&item) else { continue; };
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

export_provider!(XDMovies);
