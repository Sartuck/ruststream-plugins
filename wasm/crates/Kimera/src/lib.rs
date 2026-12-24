use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://kimeraweb.com";
const NAME: &str = "Kimera";

#[derive(Default)]
pub struct Kimera;

fn extract_json_script<'a>(html: &'a str, marker: &str) -> Option<&'a str> {
    let idx = html.find(marker)?;
    let after = &html[idx..];
    let gt = after.find('>')? + 1;
    let rest = &after[gt..];
    let end = rest.find("</script>")?;
    Some(rest[..end].trim())
}

fn parse_catalog(html: &str) -> (Vec<SearchResponse>, bool) {
    let Some(raw) = extract_json_script(html, "id=\"catalog-initial-data\"") else {
        return (vec![], false);
    };
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return (vec![], false);
    };
    let has_next = val.get("has_next").and_then(|v| v.as_bool()).unwrap_or(false);
    let items = val
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let title = item
                        .get("name")
                        .or_else(|| item.get("title"))
                        .and_then(|v| v.as_str())?
                        .to_string();
                    let url = item
                        .get("url")
                        .or_else(|| item.get("title_url"))
                        .and_then(|v| v.as_str())
                        .map(|u| fix_url(MAIN_URL, u))?;
                    let poster = item
                        .get("poster")
                        .or_else(|| item.get("image"))
                        .or_else(|| item.get("cover_url"))
                        .and_then(|v| v.as_str())
                        .map(|p| fix_url(MAIN_URL, p));
                    let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    let tv_type = match kind {
                        "movie" => "Movie",
                        "anime" => "Anime",
                        "drama" => "AsianDrama",
                        _ => "TvSeries",
                    };
                    Some(SearchResponse {
                        name: title,
                        url,
                        api_name: NAME.into(),
                        tv_type: tv_type.into(),
                        poster_url: poster,
                        ..Default::default()
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (items, has_next)
}

impl Provider for Kimera {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "mx".into(),
            supported_types: vec![
                "Movie".into(),
                "TvSeries".into(),
                "Anime".into(),
                "AsianDrama".into(),
            ],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Últimos agregados".into(),
                    data: "sort=added".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Películas".into(),
                    data: "type=movie".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Series".into(),
                    data: "type=series".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "type=anime".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Doramas".into(),
                    data: "type=drama".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let query = if req.data.is_empty() { "sort=added" } else { req.data.as_str() };
        let url = format!("{MAIN_URL}/catalog?{query}&page={page}");
        let html = host::http_get(&url)?;
        let (list, has_next) = parse_catalog(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Últimos agregados".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/catalog?q={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_catalog(&html).0)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let raw = extract_json_script(&html, "data-element=\"title-data\"").unwrap_or("{}");
        let val: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
        let info = val.get("info").unwrap_or(&val);
        let title = info
            .get("name")
            .or_else(|| info.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("Kimera")
            .to_string();
        let poster = info
            .get("poster")
            .or_else(|| info.get("cover_url"))
            .and_then(|v| v.as_str())
            .map(|p| fix_url(MAIN_URL, p));
        let plot = info
            .get("description")
            .or_else(|| info.get("synopsis"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let year = info
            .get("year")
            .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
            .map(|y| y as i32);

        let mut episodes = Vec::new();
        let id = url.trim_end_matches('/').rsplit('-').next().unwrap_or_default();
        // shortcut: first 10 pages (30 episodes each) per title.
        for page in 1..=10 {
            if url.contains("/movies/") {
                break;
            }
            let api = format!("{MAIN_URL}/api/titles/{id}/content?sort=asc&page={page}");
            let Ok(body) = host::http_get(&api) else { break };
            let content: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            for season in content.get("seasons").and_then(|v| v.as_array()).into_iter().flatten() {
                let s_num = season.get("number").and_then(|v| v.as_f64()).unwrap_or(1.0) as u32;
                for ep in season.get("items").and_then(|v| v.as_array()).into_iter().flatten() {
                    let Some(ep_url) = ep.get("url").and_then(|v| v.as_str()) else { continue };
                    episodes.push(Episode {
                        data: fix_url(MAIN_URL, ep_url),
                        name: ep.get("name").and_then(|v| v.as_str()).map(str::to_string),
                        season: Some(s_num),
                        episode: ep.get("number").and_then(|v| v.as_f64()).map(|n| n as u32),
                        ..Default::default()
                    });
                }
            }
            let more = content.get("has_next").and_then(|v| v.as_bool()).unwrap_or(false);
            if !more {
                break;
            }
        }
        let kind = info.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let tv_type = match kind {
            "movie" => "Movie",
            "anime" => "Anime",
            "drama" => "AsianDrama",
            "series" | "serie" | "tv" => "TvSeries",
            _ => {
                if episodes.is_empty() {
                    "Movie"
                } else {
                    "TvSeries"
                }
            }
        };
        if episodes.is_empty() {
            episodes.push(Episode {
                data: format!("{}/watch", url.trim_end_matches('/')),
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
        let raw = extract_json_script(&html, "data-element=\"watch-data\"")
            .or_else(|| extract_json_script(&html, "id=\"watch-initial-data\""))
            .or_else(|| extract_json_script(&html, "data-element=\"content-data\""))
            .or_else(|| extract_json_script(&html, "id=\"content-data\""))
            .unwrap_or("{}");
        let val: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
        let mut links = Vec::new();
        let categories = val
            .get("playback")
            .or_else(|| val.get("item").and_then(|i| i.get("playback_categories")))
            .and_then(|v| v.as_array());
        if let Some(cats) = categories {
            for cat in cats {
                let cat_name = cat.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(opts) = cat.get("playback_options").and_then(|v| v.as_array()) {
                    for opt in opts {
                        let opt_name = opt.get("name").and_then(|v| v.as_str()).unwrap_or("Stream");
                        if let Some(u) = opt.get("url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                            let full = fix_url(MAIN_URL, u);
                            let label = if cat_name.is_empty() {
                                opt_name.to_string()
                            } else {
                                format!("{cat_name} - {opt_name}")
                            };
                            links.push(ExtractorLink {
                                source: NAME.into(),
                                name: label,
                                url: full.clone(),
                                referer: format!("{MAIN_URL}/"),
                                quality: 1080,
                                is_m3u8: full.contains(".m3u8")
                                    || opt.get("type").and_then(|v| v.as_str()).is_some_and(|t| t.starts_with("hls")),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }
        Ok(label_links(links))
    }
}

export_provider!(Kimera);
