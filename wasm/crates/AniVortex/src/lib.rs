use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://api.anivortex.in";
const NAME: &str = "AniVortex";

#[derive(Default)]
pub struct AniVortex;

fn api_get(url: &str) -> Result<Value, String> {
    let mut h = HashMap::new();
    h.insert("User-Agent".into(), "Dart/3.10 (dart:io)".into());
    h.insert("Accept".into(), "application/json".into());
    let body = host::http_request("GET", url, Some(h), None)?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn map_content_type(ct: &str, fallback: &str) -> &'static str {
    match ct.to_ascii_lowercase().as_str() {
        "anime_movie" | "animemovie" => "AnimeMovie",
        "anime" | "anime_series" => "Anime",
        "ova" => "OVA",
        "cartoon" => "Cartoon",
        "movie" => "Movie",
        "series" | "tv" | "tv_series" | "tvseries" => "TvSeries",
        _ => match fallback {
            "Movie" => "Movie",
            "Anime" => "Anime",
            "AnimeMovie" => "AnimeMovie",
            "Cartoon" => "Cartoon",
            _ => "TvSeries",
        },
    }
}

fn parse_items(arr: &[Value]) -> Vec<SearchResponse> {
    arr.iter()
        .filter_map(|item| {
            let id = item
                .get("id")
                .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(str::to_string)))?;
            let title = item.get("title").and_then(|v| v.as_str())?.to_string();
            let poster = item
                .get("posterUrl")
                .or_else(|| item.get("backdropUrl"))
                .and_then(|v| v.as_str())
                .map(|s| fix_url(MAIN_URL, s));
            let year = item.get("releaseYear").and_then(|v| v.as_i64()).map(|y| y as i32);
            let ct = item
                .get("contentType")
                .or_else(|| item.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let tv_type = map_content_type(ct, "TvSeries");
            Some(SearchResponse {
                name: title,
                url: format!("{MAIN_URL}/api/v1/titles/{id}"),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                year,
                ..Default::default()
            })
        })
        .collect()
}

fn quality_from_str(q: &str) -> u32 {
    if q.contains("2160") || q.contains("4K") {
        2160
    } else if q.contains("1080") {
        1080
    } else if q.contains("720") {
        720
    } else if q.contains("480") {
        480
    } else {
        1080
    }
}

impl Provider for AniVortex {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec![
                "Movie".into(),
                "TvSeries".into(),
                "Anime".into(),
                "AnimeMovie".into(),
                "Cartoon".into(),
            ],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Movies & Series".into(), data: "home:movie_series".into(), horizontal_images: false },
                MainPageRequest { name: "Anime".into(), data: "home:anime".into(), horizontal_images: false },
                MainPageRequest { name: "Netflix".into(), data: "ott:netflix".into(), horizontal_images: false },
                MainPageRequest { name: "Prime Video".into(), data: "ott:prime-video".into(), horizontal_images: false },
                MainPageRequest { name: "Disney+ Hotstar".into(), data: "ott:disney-plus".into(), horizontal_images: false },
                MainPageRequest { name: "Explore".into(), data: "explore".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "home:movie_series"
        } else {
            req.data.as_str()
        };
        if let Some(catalog) = data.strip_prefix("home:") {
            if page > 1 {
                return Ok(HomePageResponse {
                    items: vec![],
                    has_next: false,
                });
            }
            let val = api_get(&format!("{MAIN_URL}/api/v1/catalog/home?catalog={catalog}"))?;
            let mut items = Vec::new();
            if let Some(sections) = val.get("sections").and_then(|v| v.as_array()) {
                for sec in sections {
                    let sec_title = sec
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Featured")
                        .to_string();
                    let list = sec
                        .get("items")
                        .and_then(|v| v.as_array())
                        .map(|a| parse_items(a))
                        .unwrap_or_default();
                    let is_hero = sec
                        .get("presentation")
                        .and_then(|v| v.as_str())
                        .map(|s| s == "hero")
                        .unwrap_or(false);
                    if !list.is_empty() {
                        items.push(HomePageList {
                            name: sec_title,
                            list,
                            is_horizontal_images: req.horizontal_images || is_hero,
                        });
                    }
                }
            }
            return Ok(HomePageResponse {
                items,
                has_next: false,
            });
        }

        let url = if let Some(ott) = data.strip_prefix("ott:") {
            format!("{MAIN_URL}/api/v1/catalog/ott-platforms/{ott}/titles?sort=popular&include_adult=false&limit=24&page={page}")
        } else {
            format!("{MAIN_URL}/api/v1/catalog/explore?include_adult=false&limit=24&page={page}")
        };
        let val = api_get(&url)?;
        let arr = val
            .get("items")
            .or_else(|| val.get("results"))
            .and_then(|v| v.as_array())
            .map(|a| parse_items(a))
            .unwrap_or_default();
        let has_next = val
            .get("hasMore")
            .or_else(|| val.get("hasNext"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Explore".into()
                } else {
                    req.name
                },
                list: arr,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/api/v1/search?q={}&page={page}", url_encode(query));
        let val = api_get(&url)?;
        Ok(val
            .get("items")
            .or_else(|| val.get("results"))
            .and_then(|v| v.as_array())
            .map(|a| parse_items(a))
            .unwrap_or_default())
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let val = api_get(url)?;
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let poster = val
            .get("posterUrl")
            .and_then(|v| v.as_str())
            .map(|s| fix_url(MAIN_URL, s));
        let plot = val
            .get("overview")
            .or_else(|| val.get("description"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let year = val.get("releaseYear").and_then(|v| v.as_i64()).map(|y| y as i32);

        let mut episodes = Vec::new();
        if let Some(seasons) = val.get("seasons").and_then(|v| v.as_array()) {
            for season in seasons {
                let s_num = season.get("seasonNumber").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                if let Some(eps) = season.get("episodes").and_then(|v| v.as_array()) {
                    for ep in eps {
                        let e_num = ep.get("episodeNumber").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                        let ep_name = ep.get("title").and_then(|v| v.as_str()).map(str::to_string);
                        let data = ep
                            .get("streams")
                            .map(|s| s.to_string())
                            .or_else(|| {
                                ep.get("id")
                                    .and_then(|v| v.as_i64())
                                    .map(|id| format!("{MAIN_URL}/api/v1/episodes/{id}/streams"))
                            })
                            .unwrap_or_default();
                        if !data.is_empty() {
                            episodes.push(Episode {
                                data,
                                name: ep_name,
                                season: Some(s_num),
                                episode: Some(e_num),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }

        let fallback_type = if episodes.is_empty() {
            if let Some(streams) = val.get("streams") {
                episodes.push(Episode {
                    data: streams.to_string(),
                    name: Some(title.clone()),
                    season: Some(1),
                    episode: Some(1),
                    ..Default::default()
                });
            }
            "Movie"
        } else {
            "TvSeries"
        };
        let ct = val
            .get("contentType")
            .or_else(|| val.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let tv_type = map_content_type(ct, fallback_type);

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
        let val: Value = if data.trim_start().starts_with("http") {
            api_get(data)?
        } else {
            serde_json::from_str(data).map_err(|e| e.to_string())?
        };
        let arr = val
            .as_array()
            .or_else(|| val.get("streams").and_then(|v| v.as_array()));
        let Some(streams) = arr else {
            return Ok(vec![]);
        };
        let mut links = Vec::new();
        for s in streams {
            let Some(u) = s.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            let q_str = s.get("quality").and_then(|v| v.as_str()).unwrap_or("1080p");
            let label = s
                .get("label")
                .or_else(|| s.get("server"))
                .and_then(|v| v.as_str())
                .unwrap_or(NAME);
            let mut headers = HashMap::new();
            if let Some(obj) = s.get("headers").and_then(|v| v.as_object()) {
                for (k, v) in obj {
                    if let Some(vs) = v.as_str() {
                        headers.insert(k.clone(), vs.to_string());
                    }
                }
            }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: format!("{label} {q_str}"),
                url: u.into(),
                referer: format!("{MAIN_URL}/"),
                quality: quality_from_str(q_str),
                is_m3u8: u.contains(".m3u8"),
                headers,
            });
        }
        Ok(label_links(links))
    }
}

export_provider!(AniVortex);
