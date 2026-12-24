use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::{json, Value};

const MAIN_URL: &str = "https://mapi.elochkaigolochla.com";
const NAME: &str = "AllMovieLand";

#[derive(Default)]
pub struct AllMovieLandProvider;

fn base_url(url: &str) -> String {
    if let Some(scheme_end) = url.find("://") {
        let rest = &url[scheme_end + 3..];
        let host_end = rest.find('/').unwrap_or(rest.len());
        url[..scheme_end + 3 + host_end].to_string()
    } else {
        url.to_string()
    }
}

fn extract_json_object(script: &str) -> Option<&str> {
    let start = script.find('{')?;
    let end = script.rfind('}')?;
    if end > start {
        Some(&script[start..=end])
    } else {
        None
    }
}

fn clean_folder_json(raw: &str) -> String {
    let mut s = raw.to_string();
    // Strip empty array placeholders like ", []" or "[], "
    for pat in [", []", ",[]", "[], ", "[],"] {
        s = s.replace(pat, "");
    }
    s
}

fn movie_to_search(movie: &Value) -> Option<SearchResponse> {
    let title = movie
        .get("title_en")
        .or_else(|| movie.get("title_ru"))
        .and_then(|v| v.as_str())?
        .to_string();
    let kp_id = movie.get("kinopoisk_id").and_then(|v| v.as_i64())?;
    let tv_type = if movie.get("type").and_then(|v| v.as_str()) == Some("serial") {
        "TvSeries"
    } else {
        "Movie"
    };
    let poster = movie
        .get("poster")
        .and_then(|v| v.as_str())
        .map(|p| fix_url(MAIN_URL, p));
    let quality = movie
        .get("player")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|p| p.get("quality"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    Some(SearchResponse {
        name: title,
        url: format!("{MAIN_URL}/api/v1/movies/{kp_id}"),
        api_name: NAME.into(),
        tv_type: tv_type.into(),
        poster_url: poster,
        quality,
        ..Default::default()
    })
}

fn get_dl_payload(iframe_url: &str, referer: &str) -> Option<(String, String, String)> {
    let domain = base_url(iframe_url);
    let mut headers = HashMap::new();
    headers.insert("Referer".into(), referer.into());
    let html = host::http_request("GET", iframe_url, Some(headers), None).ok()?;

    let scripts = select_all(&html, "script", None);
    let script = scripts.into_iter().find(|s| s.contains("HDVBPlayer"))?;
    let json_str = extract_json_object(&script)?;
    let meta: Value = serde_json::from_str(json_str).ok()?;
    let file = meta.get("file").and_then(|v| v.as_str())?;
    let key = meta.get("key").and_then(|v| v.as_str()).unwrap_or("");
    let endpoint = if file.starts_with("http") {
        file.to_string()
    } else {
        format!("{domain}{file}")
    };

    let mut post_headers = HashMap::new();
    post_headers.insert("X-CSRF-TOKEN".into(), key.into());
    post_headers.insert("Referer".into(), iframe_url.into());
    let raw = host::http_request("POST", &endpoint, Some(post_headers), None).ok()?;
    Some((domain, key.to_string(), raw))
}

fn get_m3u8_text(player_domain: &str, token_key: &str, file_id: &str) -> Option<String> {
    let url = format!("{player_domain}/playlist/{file_id}.txt");
    let mut headers = HashMap::new();
    headers.insert("X-CSRF-TOKEN".into(), token_key.into());
    headers.insert("Referer".into(), format!("{MAIN_URL}/"));
    host::http_request("POST", &url, Some(headers), None).ok()
}

impl Provider for AllMovieLandProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![MainPageRequest {
                name: "Catalog".into(),
                data: "api/v1/catalog".into(),
                horizontal_images: false,
            }],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        if page > 1 {
            return Ok(HomePageResponse {
                items: vec![],
                has_next: false,
            });
        }
        let url = if req.data.is_empty() {
            format!("{MAIN_URL}/api/v1/catalog")
        } else {
            fix_url(MAIN_URL, &req.data)
        };
        let body = host::http_get(&url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut lists = Vec::new();
        if let Some(cats) = val
            .get("result")
            .and_then(|r| r.get("full"))
            .and_then(|f| f.as_array())
        {
            for cat in cats {
                let cat_name = cat
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Catalog")
                    .to_string();
                let list = cat
                    .get("movies")
                    .and_then(|m| m.as_array())
                    .map(|arr| arr.iter().filter_map(movie_to_search).collect())
                    .unwrap_or_default();
                lists.push(HomePageList {
                    name: cat_name,
                    list,
                    is_horizontal_images: req.horizontal_images,
                });
            }
        } else if let Some(arr) = val.get("results").and_then(|v| v.as_array()) {
            let list = arr.iter().filter_map(movie_to_search).collect();
            lists.push(HomePageList {
                name: if req.name.is_empty() {
                    "Catalog".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            });
        }
        Ok(HomePageResponse {
            items: lists,
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!(
            "{MAIN_URL}/api/v1/new-search/movies?title={}&page=1&limit=20",
            url_encode(query.trim())
        );
        let body = host::http_get(&url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let results = val
            .get("results")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(movie_to_search).collect())
            .unwrap_or_default();
        Ok(results)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let body = host::http_get(url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let detail = val.get("result").unwrap_or(&Value::Null);

        let title = detail
            .get("title_en")
            .or_else(|| detail.get("title_ru"))
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let is_serial = detail.get("type").and_then(|v| v.as_str()) == Some("serial");
        let poster = detail
            .get("poster")
            .and_then(|v| v.as_str())
            .map(|p| fix_url(MAIN_URL, p));
        let plot = detail
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let year = detail.get("year").and_then(|v| v.as_i64()).map(|y| y as i32);
        let players = detail
            .get("player")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let mut episodes = Vec::new();
        if is_serial {
            for p in &players {
                let Some(iframe_url) = p.get("url").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some((domain, token_key, raw)) =
                    get_dl_payload(iframe_url, &format!("{MAIN_URL}/"))
                else {
                    continue;
                };
                let cleaned = clean_folder_json(&raw);
                let Ok(Value::Array(seasons)) = serde_json::from_str::<Value>(&cleaned) else {
                    continue;
                };
                for (s_idx, s) in seasons.iter().enumerate() {
                    let s_num = s
                        .get("id")
                        .and_then(|v| v.as_str())
                        .and_then(|x| x.parse::<u32>().ok())
                        .unwrap_or((s_idx + 1) as u32);
                    if let Some(ep_folders) = s.get("folder").and_then(|v| v.as_array()) {
                        for (e_idx, ep) in ep_folders.iter().enumerate() {
                            let ep_num = ep
                                .get("episode")
                                .and_then(|v| v.as_str())
                                .and_then(|x| x.parse::<u32>().ok())
                                .unwrap_or((e_idx + 1) as u32);
                            let ep_title = ep
                                .get("title")
                                .and_then(|v| v.as_str())
                                .filter(|t| !t.trim().is_empty())
                                .map(str::to_string)
                                .unwrap_or_else(|| format!("Episode {ep_num}"));
                            let files = ep.get("folder").cloned().unwrap_or(Value::Array(vec![]));
                            let ep_data = json!({
                                "playerDomain": domain,
                                "tokenKey": token_key,
                                "files": files,
                            })
                            .to_string();
                            episodes.push(Episode {
                                data: ep_data,
                                name: Some(ep_title),
                                season: Some(s_num),
                                episode: Some(ep_num),
                                ..Default::default()
                            });
                        }
                    }
                }
                if !episodes.is_empty() {
                    break;
                }
            }
        } else if !players.is_empty() {
            episodes.push(Episode {
                data: json!({ "players": players }).to_string(),
                name: Some("Episode 1".into()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: if is_serial { "TvSeries" } else { "Movie" }.into(),
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let Ok(val) = serde_json::from_str::<Value>(data) else {
            return Ok(vec![]);
        };
        let mut links = Vec::new();

        // Series EpisodeData: { playerDomain, tokenKey, files }
        if let Some(files) = val.get("files").and_then(|v| v.as_array()) {
            let domain = val.get("playerDomain").and_then(|v| v.as_str()).unwrap_or("");
            let token = val.get("tokenKey").and_then(|v| v.as_str()).unwrap_or("");
            for f in files {
                let Some(file_id) = f.get("file").and_then(|v| v.as_str()) else {
                    continue;
                };
                if let Some(m3u8) = get_m3u8_text(domain, token, file_id) {
                    let label = f
                        .get("title")
                        .or_else(|| f.get("translator"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Stream");
                    let url_clean = m3u8.trim().to_string();
                    if !url_clean.is_empty() {
                        links.push(ExtractorLink {
                            source: NAME.into(),
                            name: label.into(),
                            url: url_clean.clone(),
                            referer: format!("{MAIN_URL}/"),
                            quality: 1080,
                            is_m3u8: url_clean.contains(".m3u8"),
                            ..Default::default()
                        });
                    }
                }
            }
            return Ok(links);
        }

        // Movie players: { players: [...] }
        if let Some(players) = val.get("players").and_then(|v| v.as_array()) {
            for p in players {
                let Some(iframe_url) = p.get("url").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some((domain, token_key, raw)) =
                    get_dl_payload(iframe_url, &format!("{MAIN_URL}/"))
                else {
                    continue;
                };
                let cleaned = clean_folder_json(&raw);
                if let Ok(Value::Array(files)) = serde_json::from_str::<Value>(&cleaned) {
                    for f in files {
                        let Some(file_id) = f.get("file").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        if let Some(m3u8) = get_m3u8_text(&domain, &token_key, file_id) {
                            let label = f
                                .get("title")
                                .or_else(|| f.get("translator"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("Stream");
                            let url_clean = m3u8.trim().to_string();
                            if !url_clean.is_empty() {
                                links.push(ExtractorLink {
                                    source: NAME.into(),
                                    name: label.into(),
                                    url: url_clean.clone(),
                                    referer: format!("{MAIN_URL}/"),
                                    quality: 1080,
                                    is_m3u8: url_clean.contains(".m3u8"),
                                    ..Default::default()
                                });
                            }
                        }
                    }
                }
            }
        }

        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(AllMovieLandProvider);
