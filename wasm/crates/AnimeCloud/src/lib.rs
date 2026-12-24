use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::{json, Value};

const MAIN_URL: &str = "https://fireani.me";
const NAME: &str = "Animecloud";

#[derive(Default)]
pub struct AnimeCloud;

fn json_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Content-Type".into(), "application/json".into());
    h
}

fn map_type(raw: Option<&str>) -> &'static str {
    let low = raw.unwrap_or_default().to_ascii_lowercase();
    if low.contains("movie") || low.contains("film") {
        "AnimeMovie"
    } else if low.contains("ova") {
        "OVA"
    } else {
        "Anime"
    }
}

fn parse_items(body: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(body) else {
        return vec![];
    };
    let Some(arr) = val.get("data").and_then(|v| v.as_array()) else {
        return vec![];
    };
    arr.iter()
        .filter_map(|item| {
            let title = item.get("title").and_then(|v| v.as_str())?.to_string();
            let slug = item.get("slug").and_then(|v| v.as_str())?;
            let poster = item
                .get("poster")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|p| format!("{MAIN_URL}/img/posters/{p}"));
            let tv_type = map_type(
                item.get("type")
                    .or_else(|| item.get("format"))
                    .and_then(|v| v.as_str()),
            );
            Some(SearchResponse {
                name: title,
                url: format!("{MAIN_URL}/anime/{slug}"),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for AnimeCloud {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "de".into(),
            supported_types: vec!["Movie".into(), "Anime".into(), "AnimeMovie".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Trending".into(),
                    data: "ListAnimesByViewCount".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Neueste".into(),
                    data: "ListAnimesByDate".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Action".into(),
                    data: "ListAnimesByGenre|Action".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Romance".into(),
                    data: "ListAnimesByGenre|Romance".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Comedy".into(),
                    data: "ListAnimesByGenre|Comedy".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "ListAnimesByViewCount"
        } else {
            req.data.as_str()
        };
        let (service, genre) = match data.split_once('|') {
            Some((s, g)) => (s, Some(g)),
            None => (data, None),
        };
        let url = format!("{MAIN_URL}/api.v1.anime.AnimeService/{service}");
        let payload = match genre {
            Some(g) => json!({ "page": page, "genre": g }),
            None => json!({ "page": page }),
        };
        let body = host::http_request("POST", &url, Some(json_headers()), Some(&payload.to_string()))?;
        let list = parse_items(&body);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Trending".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/api.v1.AnimeSearchService/SearchAnimes");
        let payload = json!({ "q": query });
        let body = host::http_request("POST", &url, Some(json_headers()), Some(&payload.to_string()))?;
        Ok(parse_items(&body))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let slug = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let api_url = format!("{MAIN_URL}/api.v1.anime.AnimeService/GetAnime");
        let payload = json!({ "slug": slug });
        let body = host::http_request("POST", &api_url, Some(json_headers()), Some(&payload.to_string()))?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let data = val.get("data").unwrap_or(&Value::Null);

        let title = data
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Anime")
            .to_string();
        let plot = data.get("desc").and_then(|v| v.as_str()).map(str::to_string);
        let poster = data
            .get("poster")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|p| format!("{MAIN_URL}/img/posters/{p}"));
        let year = data.get("start").and_then(|v| v.as_i64()).map(|y| y as i32);
        let anime_slug = data.get("slug").and_then(|v| v.as_str()).unwrap_or(slug);

        let mut episodes = Vec::new();
        if let Some(seasons) = data.get("animeSeasons").and_then(|v| v.as_array()) {
            for s in seasons {
                let season_raw = s.get("season").and_then(|v| v.as_str()).unwrap_or("1");
                let is_film = season_raw.to_ascii_lowercase().contains("filme");
                let season_num = if is_film {
                    0u32
                } else {
                    season_raw.parse::<u32>().unwrap_or(1)
                };
                let search_season = if is_film { "Filme" } else { season_raw };

                if let Some(eps) = s.get("animeEpisodes").and_then(|v| v.as_array()) {
                    for ep in eps {
                        let ep_str = ep
                            .get("episode")
                            .and_then(|v| {
                                v.as_str()
                                    .map(str::to_string)
                                    .or_else(|| v.as_u64().map(|n| n.to_string()))
                            })
                            .unwrap_or_else(|| "1".into());
                        let ep_num = ep_str.parse::<u32>().unwrap_or(1);
                        let ep_data = json!({
                            "slug": anime_slug,
                            "season": search_season,
                            "episode": ep_str
                        })
                        .to_string();
                        episodes.push(Episode {
                            data: ep_data,
                            name: Some(format!("Episode {ep_str}")),
                            season: Some(season_num),
                            episode: Some(ep_num),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        let only_films = !episodes.is_empty() && episodes.iter().all(|e| e.season == Some(0));
        let tv_type = if only_films {
            "AnimeMovie"
        } else {
            map_type(
                data.get("type")
                    .or_else(|| data.get("format"))
                    .and_then(|v| v.as_str()),
            )
        };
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
        let payload = if let Ok(v) = serde_json::from_str::<Value>(data) {
            v
        } else {
            let slug = between(data, "slug=", "&").unwrap_or("");
            let season = between(data, "season=", "&").unwrap_or("1");
            let episode = data.rsplit("episode=").next().unwrap_or("1");
            json!({ "slug": slug, "season": season, "episode": episode })
        };

        let api_url = format!("{MAIN_URL}/api.v1.anime.AnimeService/GetEpisode");
        let body = host::http_request("POST", &api_url, Some(json_headers()), Some(&payload.to_string()))?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut links = Vec::new();
        if let Some(arr) = val
            .get("data")
            .and_then(|d| d.get("animeEpisodeLinks"))
            .and_then(|v| v.as_array())
        {
            for item in arr {
                let Some(link) = item.get("link").and_then(|v| v.as_str()) else {
                    continue;
                };
                if link.is_empty() {
                    continue;
                }
                let lang_tag = item
                    .get("lang")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_uppercase();
                let srv_name = item.get("name").and_then(|v| v.as_str()).unwrap_or("Stream");
                let label = if lang_tag.is_empty() {
                    format!("{NAME} {srv_name}")
                } else {
                    format!("{NAME} {lang_tag} {srv_name}")
                };
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: label,
                    url: fix_url(MAIN_URL, link),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: link.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(label_links(links))
    }
}

export_provider!(AnimeCloud);
