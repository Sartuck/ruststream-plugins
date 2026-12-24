use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;
use std::collections::HashMap;

const MAIN_URL: &str = "https://z4.idlixku.com";
const NAME: &str = "Idlix";

#[derive(Default)]
pub struct IdlixProvider;

fn api_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Accept".into(), "application/json, text/plain, */*".into());
    h.insert("Origin".into(), MAIN_URL.into());
    h.insert("Referer".into(), format!("{MAIN_URL}/"));
    h
}

fn fix_poster(raw: &str) -> String {
    if raw.starts_with("http") {
        raw.to_string()
    } else if raw.starts_with('/') {
        format!("https://image.tmdb.org/t/p/w342{raw}")
    } else {
        fix_url(MAIN_URL, raw)
    }
}

fn parse_items(json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let arr = val
        .get("data")
        .and_then(|v| v.as_array())
        .or_else(|| val.get("results").and_then(|v| v.as_array()))
        .or_else(|| val.get("items").and_then(|v| v.as_array()))
        .or_else(|| val.as_array());
    let Some(items) = arr else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|item| {
            let title = item
                .get("title")
                .or_else(|| item.get("name"))
                .and_then(|v| v.as_str())?
                .to_string();
            let slug = item.get("slug").and_then(|v| v.as_str())?;
            let kind = item
                .get("type")
                .or_else(|| item.get("mediaType"))
                .or_else(|| item.get("contentType"))
                .or_else(|| item.get("contentType"))
                .and_then(|v| v.as_str())
                .unwrap_or("movie");
            let tv_type = match kind.to_ascii_lowercase().as_str() {
                "anime" => "Anime",
                "drama" | "kdrama" | "asiandrama" => "AsianDrama",
                "series" | "tv" | "tvseries" | "tv_series" => "TvSeries",
                _ => "Movie",
            };
            let is_series = tv_type != "Movie";
            let url = if is_series {
                format!("{MAIN_URL}/api/series/{slug}")
            } else {
                format!("{MAIN_URL}/api/movies/{slug}")
            };
            let poster = item
                .get("poster")
                .or_else(|| item.get("poster_path"))
                .or_else(|| item.get("posterPath"))
                .or_else(|| item.get("posterPath"))
                .or_else(|| item.get("image"))
                .and_then(|v| v.as_str())
                .map(fix_poster);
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
}

impl Provider for IdlixProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "id".into(),
            supported_types: vec![
                "Movie".into(),
                "TvSeries".into(),
                "Anime".into(),
                "AsianDrama".into(),
            ],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Movie Terbaru".into(),
                    data: "api/movies?sort=createdAt".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movie Populer".into(),
                    data: "api/movies?sort=views".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Series Terbaru".into(),
                    data: "api/series?sort=createdAt".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "api/browse?genre=Animation".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Drama Korea".into(),
                    data: "api/browse?country=KR".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let url = if req.data.is_empty() {
            format!("{MAIN_URL}/api/movies?page={page}&limit=36&sort=createdAt")
        } else if req.data.contains("%d") {
            req.data.replace("%d", &page.to_string())
        } else {
            let base = if req.data.starts_with("http") {
                req.data.clone()
            } else {
                format!("{MAIN_URL}/{}", req.data.trim_start_matches('/'))
            };
            let sep = if base.contains('?') { '&' } else { '?' };
            format!("{base}{sep}page={page}&limit=36")
        };
        let body = host::http_request("GET", &url, Some(api_headers()), None)?;
        let list = parse_items(&body);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Movie Terbaru".into()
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
            "{MAIN_URL}/api/browse?q={}&page={page}&limit=36",
            url_encode(query)
        );
        let body = host::http_request("GET", &url, Some(api_headers()), None)?;
        Ok(parse_items(&body))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let body = host::http_request("GET", url, Some(api_headers()), None)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let data = val.get("data").unwrap_or(&val);

        let title = data
            .get("title")
            .or_else(|| data.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let poster = data
            .get("poster")
            .or_else(|| data.get("poster_path"))
            .and_then(|v| v.as_str())
            .map(fix_poster);
        let plot = data
            .get("overview")
            .or_else(|| data.get("synopsis"))
            .and_then(|v| v.as_str())
            .map(str::to_string);

        let mut episodes = Vec::new();
        if let Some(seasons) = data.get("seasons").and_then(|v| v.as_array()) {
            for s in seasons {
                let s_num = s
                    .get("seasonNumber")
                    .or_else(|| s.get("season"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32;
                if let Some(eps) = s.get("episodes").and_then(|v| v.as_array()) {
                    for (idx, ep) in eps.iter().enumerate() {
                        let e_num = ep
                            .get("episodeNumber")
                            .or_else(|| ep.get("episode"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or((idx + 1) as u64) as u32;
                        let ep_name = ep
                            .get("title")
                            .and_then(|v| v.as_str())
                            .map(str::to_string);
                        let ep_data = ep
                            .get("streamUrl")
                            .or_else(|| ep.get("iframe"))
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| ep.to_string());
                        episodes.push(Episode {
                            data: ep_data,
                            name: ep_name,
                            season: Some(s_num),
                            episode: Some(e_num),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        let kind = data
            .get("type")
            .or_else(|| data.get("mediaType"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let tv_type = match kind.to_ascii_lowercase().as_str() {
            "anime" => "Anime",
            "drama" | "kdrama" | "asiandrama" => "AsianDrama",
            "series" | "tv" | "tvseries" | "tv_series" => "TvSeries",
            _ => {
                if episodes.is_empty() && !url.contains("/api/series/") {
                    "Movie"
                } else {
                    "TvSeries"
                }
            }
        };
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
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let mut links = Vec::new();
        if data.starts_with("http") && !data.contains("/api/") {
            links.push(ExtractorLink {
                source: NAME.into(),
                name: NAME.into(),
                url: data.into(),
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8: data.contains(".m3u8"),
                ..Default::default()
            });
            return Ok(links);
        }
        let body = if data.starts_with("http") {
            host::http_request("GET", data, Some(api_headers()), None)?
        } else {
            data.to_string()
        };
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let obj = val.get("data").unwrap_or(&val);
        for key in ["streamUrl", "iframe", "url", "file"] {
            if let Some(u) = obj.get(key).and_then(|v| v.as_str()) {
                if u.starts_with("http") {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: NAME.into(),
                        url: u.into(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 720,
                        is_m3u8: u.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
        if let Some(arr) = obj.get("sources").and_then(|v| v.as_array()) {
            for s in arr {
                if let Some(u) = s
                    .get("file")
                    .or_else(|| s.get("url"))
                    .and_then(|v| v.as_str())
                {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: s
                            .get("label")
                            .and_then(|v| v.as_str())
                            .unwrap_or(NAME)
                            .into(),
                        url: u.into(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 720,
                        is_m3u8: u.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(IdlixProvider);
