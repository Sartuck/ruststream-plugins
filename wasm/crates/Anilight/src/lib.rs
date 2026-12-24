use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::{json, Value};

const MAIN_URL: &str = "https://anilight.live";
const API_URL: &str = "https://api.anilight.live";
const NAME: &str = "Anilight";

#[derive(Default)]
pub struct Anilight;

fn api_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Referer".into(), format!("{MAIN_URL}/"));
    h.insert("Origin".into(), MAIN_URL.into());
    h
}

fn pick_title(v: &Value) -> Option<String> {
    let t = v.get("title")?;
    t.get("english")
        .or_else(|| t.get("romaji"))
        .or_else(|| t.get("native"))
        .or(Some(t))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn pick_poster(v: &Value) -> Option<String> {
    let c = v.get("coverImage")?;
    c.get("extraLarge")
        .or_else(|| c.get("large"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| fix_url(MAIN_URL, s))
}

fn map_format(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or_default().to_ascii_uppercase().as_str() {
        "MOVIE" => "AnimeMovie",
        "OVA" => "OVA",
        _ => "Anime",
    }
}

fn parse_media_list(body: &str) -> (Vec<SearchResponse>, bool) {
    let Ok(val) = serde_json::from_str::<Value>(body) else {
        return (vec![], false);
    };
    let has_next = val
        .get("pageInfo")
        .and_then(|p| p.get("hasNextPage"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let list = val
        .get("media")
        .and_then(|m| m.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let title = pick_title(item)?;
                    let slug = item.get("slug").and_then(|v| v.as_str())?;
                    let tv_type = map_format(
                        item.get("format")
                            .or_else(|| item.get("type"))
                            .and_then(|v| v.as_str()),
                    );
                    Some(SearchResponse {
                        name: title,
                        url: format!("{API_URL}/api/anime/{slug}"),
                        api_name: NAME.into(),
                        tv_type: tv_type.into(),
                        poster_url: pick_poster(item),
                        ..Default::default()
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (list, has_next)
}

impl Provider for Anilight {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Trending".into(),
                    data: "sort=TRENDING_DESC".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "sort=POPULARITY_DESC".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Rated".into(),
                    data: "sort=SCORE_DESC".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Latest".into(),
                    data: "sort=UPDATED_AT_DESC".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "format=MOVIE&sort=POPULARITY_DESC".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let filter = if req.data.is_empty() {
            "sort=TRENDING_DESC"
        } else {
            req.data.as_str()
        };
        let url = format!("{API_URL}/api/filter?page={page}&{filter}");
        let body = host::http_request("GET", &url, Some(api_headers()), None)?;
        let (list, has_next) = parse_media_list(&body);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Trending".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{API_URL}/api/filter?page={page}&search={}", url_encode(query));
        let body = host::http_request("GET", &url, Some(api_headers()), None)?;
        let (list, _) = parse_media_list(&body);
        Ok(list)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let detail_body = host::http_request("GET", url, Some(api_headers()), None)?;
        let detail: Value = serde_json::from_str(&detail_body).unwrap_or(Value::Null);
        let title = pick_title(&detail).unwrap_or_else(|| "Untitled".into());
        let poster = detail
            .get("tmdb")
            .and_then(|t| t.get("poster"))
            .and_then(|v| v.as_str())
            .map(|s| fix_url(MAIN_URL, s))
            .or_else(|| pick_poster(&detail));
        let plot = detail
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::to_string);

        let watch_url = url.replace("/api/anime/", "/api/watch/");
        let watch_body = host::http_request("GET", &watch_url, Some(api_headers()), None)?;
        let watch: Value = serde_json::from_str(&watch_body).unwrap_or(Value::Null);
        let anime_id = watch.get("id").and_then(|v| v.as_i64()).unwrap_or(0);

        let mut providers = Vec::new();
        if let Some(srv) = watch.get("servers") {
            if let Some(arr) = srv.get("subProviders").and_then(|v| v.as_array()) {
                providers.extend(arr.iter().cloned());
            }
            if let Some(arr) = srv.get("dubProviders").and_then(|v| v.as_array()) {
                providers.extend(arr.iter().cloned());
            }
        }

        let mut episodes = Vec::new();
        if let Some(eps) = watch.get("episodes").and_then(|v| v.as_array()) {
            for (idx, ep) in eps.iter().enumerate() {
                let num = ep
                    .get("number")
                    .and_then(|v| v.as_u64())
                    .unwrap_or((idx + 1) as u64) as u32;
                let ep_title = ep
                    .get("title")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let embed_sub = ep
                    .get("embed_url")
                    .and_then(|e| e.get("sub"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let embed_dub = ep
                    .get("embed_url")
                    .and_then(|e| e.get("dub"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                let ep_data = json!({
                    "id": anime_id,
                    "epNum": num,
                    "embedSub": embed_sub,
                    "embedDub": embed_dub,
                    "providers": providers,
                })
                .to_string();
                episodes.push(Episode {
                    data: ep_data,
                    name: ep_title,
                    season: Some(1),
                    episode: Some(num),
                    poster_url: ep["img"].as_str().map(str::to_string),
                    description: ep["description"].as_str().map(str::to_string),
                    air_date: ep["airedAt"].as_str().and_then(unix_ms),
                    ..Default::default()
                });
            }
        }
        add_dubs(&mut episodes, |e| {
            let mut data: Value = serde_json::from_str(&e.data).ok()?;
            if data["embedDub"].as_str()?.is_empty() {
                return None;
            }
            data["dub"] = true.into();
            Some(data.to_string())
        });
        let ids = [("AniList", &detail["anilistId"]), ("MyAnimeList", &detail["idMal"])];

        let tv_type = map_format(
            detail
                .get("format")
                .or_else(|| detail.get("type"))
                .and_then(|v| v.as_str()),
        );
        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            sync_ids: ids.into_iter().filter_map(|(k, id)| Some((k.to_string(), id.as_u64()?.to_string()))).collect(),
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let Ok(val) = serde_json::from_str::<Value>(data) else {
            return Ok(vec![]);
        };
        let mut links = Vec::new();
        let sub = ("embedSub", "MegaPlay Sub");
        let dub = ("embedDub", "MegaPlay Dub");
        // An episode without a subbed version keeps its dubbed one.
        let only_dub = val["dub"] == true || val["embedSub"].as_str().unwrap_or_default().is_empty();
        for (key, label) in [if only_dub { dub } else { sub }] {
            if let Some(u) = val.get(key).and_then(|v| v.as_str()) {
                if !u.is_empty() {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: label.into(),
                        url: u.into(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 1080,
                        is_m3u8: u.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Anilight);
