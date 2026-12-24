use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::{json, Value};

const MAIN_URL: &str = "https://allanime.day";
const API_URL: &str = "https://api.allanime.day/api";
const REFERER: &str = "https://mkissa.to";
const NAME: &str = "Anichi";

const MAIN_PAGE_HASH: &str = "a24c500a1b765c68ae1d8dd85174931f661c71369c89b92b88b75a725afc471c";
const DETAIL_HASH: &str = "bb263f91e5bdd048c1c978f324613aeccdfe2cbc694a419466a31edb58c0cc0b";
const SERVER_HASH: &str = "670bbf38d0868f446e2346c1e956ca2c40c416e733ca248fd54e04f1c8b99145";

#[derive(Default)]
pub struct Anichi;

fn api_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Referer".into(), REFERER.into());
    h.insert("Content-Type".into(), "application/json;charset=utf-8".into());
    h
}

fn api_get(variables: &str, hash: &str) -> Result<Value, String> {
    let ext = format!(
        "{{\"persistedQuery\":{{\"version\":1,\"sha256Hash\":\"{hash}\"}}}}"
    );
    let url = format!(
        "{API_URL}?variables={}&extensions={}",
        url_encode(variables),
        url_encode(&ext)
    );
    let body = host::http_request("GET", &url, Some(api_headers()), None)?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn api_post(variables: &str, hash: &str) -> Result<Value, String> {
    let payload = json!({
        "extensions": format!("{{\"persistedQuery\":{{\"version\":1,\"sha256Hash\":\"{hash}\"}}}}"),
        "variables": variables,
    });
    let body = host::http_request(
        "POST",
        API_URL,
        Some(api_headers()),
        Some(&payload.to_string()),
    )?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn map_anime_type(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or_default().to_ascii_lowercase().as_str() {
        "movie" => "AnimeMovie",
        "ova" => "OVA",
        _ => "Anime",
    }
}

fn parse_edges(val: &Value) -> Vec<SearchResponse> {
    let Some(edges) = val
        .get("data")
        .and_then(|d| d.get("shows"))
        .and_then(|s| s.get("edges"))
        .and_then(|e| e.as_array())
    else {
        return vec![];
    };
    edges
        .iter()
        .filter_map(|item| {
            let id = item.get("_id").and_then(|v| v.as_str())?;
            let title = item
                .get("englishName")
                .or_else(|| item.get("name"))
                .and_then(|v| v.as_str())?
                .to_string();
            let poster = item
                .get("thumbnail")
                .and_then(|v| v.as_str())
                .map(|s| fix_url("https://wp.youtube-anime.com/aln.youtube-anime.com", s));
            let tv_type = map_anime_type(item.get("type").and_then(|v| v.as_str()));
            Some(SearchResponse {
                name: title,
                url: format!("{MAIN_URL}/bangumi/{id}"),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

fn decode_source_url(raw: &str) -> String {
    if let Some(hex) = raw.strip_prefix("--") {
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .filter_map(|i| hex.get(i..i + 2).and_then(|p| u8::from_str_radix(p, 16).ok()))
            .map(|b| b ^ 0x38)
            .collect();
        if let Ok(decoded) = String::from_utf8(bytes) {
            return decoded.replace("/clock?", "/clock.json?");
        }
    }
    raw.to_string()
}

impl Provider for Anichi {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Recent Anime (Sub)".into(),
                    data: "sub|ALL".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Recent Anime (Dub)".into(),
                    data: "dub|ALL".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Japanese Anime".into(),
                    data: "sub|JP".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Chinese Donghua".into(),
                    data: "sub|CN".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let (ttype, origin) = if req.data.is_empty() {
            ("sub", "ALL")
        } else if let Some((t, o)) = req.data.split_once('|') {
            (t, o)
        } else {
            (req.data.as_str(), "ALL")
        };
        let vars = format!(
            "{{\"search\":{{}},\"limit\":26,\"page\":{page},\"translationType\":\"{ttype}\",\"countryOrigin\":\"{origin}\"}}"
        );
        let val = api_get(&vars, MAIN_PAGE_HASH)?;
        let list = parse_edges(&val);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Recent Anime".into()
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
        let q = serde_json::to_string(query).unwrap_or_else(|_| format!("\"{query}\""));
        let vars = format!(
            "{{\"search\":{{\"query\":{q}}},\"limit\":26,\"page\":{page},\"translationType\":\"sub\",\"countryOrigin\":\"ALL\"}}"
        );
        let val = api_get(&vars, MAIN_PAGE_HASH)?;
        Ok(parse_edges(&val))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let id = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let vars = format!("{{\"_id\":\"{id}\"}}");
        let val = api_post(&vars, DETAIL_HASH)?;
        let show = val.get("data").and_then(|d| d.get("show")).unwrap_or(&Value::Null);
        let title = show
            .get("englishName")
            .or_else(|| show.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Anime")
            .to_string();
        let poster = show
            .get("thumbnail")
            .and_then(|v| v.as_str())
            .map(|s| fix_url("https://wp.youtube-anime.com/aln.youtube-anime.com", s));
        let plot = show
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::to_string);

        let mut episodes = Vec::new();
        if let Some(arr) = show
            .get("availableEpisodesDetail")
            .and_then(|d| d.get("sub"))
            .and_then(|s| s.as_array())
        {
            for (idx, ep_val) in arr.iter().rev().enumerate() {
                let Some(ep_str) = ep_val.as_str() else { continue };
                let ep_num = ep_str.parse::<u32>().unwrap_or((idx + 1) as u32);
                episodes.push(Episode {
                    data: format!("{id}|{ep_str}|sub"),
                    name: Some(format!("Episode {ep_str}")),
                    season: Some(1),
                    episode: Some(ep_num),
                    ..Default::default()
                });
            }
        }

        let dubbed = show["availableEpisodesDetail"]["dub"].as_array().cloned().unwrap_or_default();
        add_dubs(&mut episodes, |e| {
            let number = e.data.split('|').nth(1)?;
            dubbed.iter().any(|d| d == number).then(|| format!("{id}|{number}|dub"))
        });

        let tv_type = map_anime_type(show.get("type").and_then(|v| v.as_str()));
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
        let parts: Vec<&str> = data.split('|').collect();
        let show_id = parts.first().copied().unwrap_or_default();
        let ep_str = parts.get(1).copied().unwrap_or("1");
        let ttype = parts.get(2).copied().unwrap_or("sub");
        let vars = format!(
            "{{\"showId\":\"{show_id}\",\"translationType\":\"{ttype}\",\"episodeString\":\"{ep_str}\"}}"
        );
        let val = api_post(&vars, SERVER_HASH)?;
        let Some(sources) = val
            .get("data")
            .and_then(|d| d.get("episode"))
            .and_then(|e| e.get("sourceUrls"))
            .and_then(|s| s.as_array())
        else {
            return Ok(vec![]);
        };

        let mut links = Vec::new();
        for src in sources {
            let Some(raw_url) = src.get("sourceUrl").and_then(|v| v.as_str()) else {
                continue;
            };
            let s_name = src
                .get("sourceName")
                .and_then(|v| v.as_str())
                .unwrap_or(NAME);
            let decoded = decode_source_url(raw_url);
            if decoded.contains("clock.json") {
                let clock_url = fix_url(MAIN_URL, &decoded);
                if let Ok(body) = host::http_request("GET", &clock_url, Some(api_headers()), None) {
                    if let Ok(cval) = serde_json::from_str::<Value>(&body) {
                        if let Some(arr) = cval.get("links").and_then(|v| v.as_array()) {
                            for l in arr {
                                if let Some(u) = l.get("link").and_then(|v| v.as_str()) {
                                    links.push(ExtractorLink {
                                        source: NAME.into(),
                                        name: s_name.into(),
                                        url: u.into(),
                                        referer: format!("{MAIN_URL}/"),
                                        quality: 1080,
                                        is_m3u8: u.contains(".m3u8")
                                            || l.get("hls").and_then(|v| v.as_bool()).unwrap_or(false),
                                        ..Default::default()
                                    });
                                }
                            }
                        }
                    }
                }
            } else if decoded.starts_with("http") && (decoded.contains(".m3u8") || decoded.contains(".mp4")) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: s_name.into(),
                    url: decoded.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: decoded.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(label_links(links))
    }
}

export_provider!(Anichi);
