use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "http://localhost:8096";
const NAME: &str = "Jellyfin";

#[derive(Default)]
pub struct Jellyfin;

fn auth_headers(token: &str) -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert(
        "Authorization".into(),
        format!(
            "MediaBrowser Client=\"RustStream\", Device=\"WASM\", DeviceId=\"ruststream-wasm\", Version=\"1.0.0\", Token=\"{token}\""
        ),
    );
    h.insert("Accept".into(), "application/json".into());
    h
}

fn parse_items(base: &str, token: &str, json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let Some(arr) = val.get("Items").and_then(|v| v.as_array()) else {
        return vec![];
    };
    arr.iter()
        .filter_map(|item| {
            let id = item.get("Id").and_then(|v| v.as_str())?;
            let title = item.get("Name").and_then(|v| v.as_str())?.to_string();
            let item_type = item.get("Type").and_then(|v| v.as_str()).unwrap_or("Movie");
            let tv_type = match item_type {
                "Series" => "TvSeries",
                _ => "Movie",
            };
            let poster = Some(format!(
                "{base}/Items/{id}/Images/Primary?api_key={token}"
            ));
            let year = item
                .get("ProductionYear")
                .and_then(|v| v.as_i64())
                .map(|y| y as i32);
            let load_url = serde_json::json!({
                "base": base,
                "token": token,
                "id": id,
                "type": item_type,
            })
            .to_string();
            Some(SearchResponse {
                name: title,
                url: load_url,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                year,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Jellyfin {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec![
                "Movie".into(),
                "TvSeries".into(),
                "Anime".into(),
                "Cartoon".into(),
            ],
            has_main_page: true,
            main_pages: vec![MainPageRequest {
                name: "Library".into(),
                data: "".into(),
                horizontal_images: false,
            }],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let cfg: Value = serde_json::from_str(&req.data).unwrap_or(Value::Null);
        let base = cfg
            .get("base")
            .and_then(|v| v.as_str())
            .unwrap_or(MAIN_URL)
            .trim_end_matches('/');
        let token = cfg.get("token").and_then(|v| v.as_str()).unwrap_or("");
        let user_id = cfg.get("userId").and_then(|v| v.as_str()).unwrap_or("");

        if token.is_empty() || user_id.is_empty() {
            return Err("Jellyfin requires configured server URL, userId, and API token".into());
        }

        let start = page.saturating_sub(1) * 50;
        let url = format!(
            "{base}/Items?userId={user_id}&startIndex={start}&limit=50&recursive=true&includeItemTypes=Movie,Series"
        );
        let body = host::http_request("GET", &url, Some(auth_headers(token)), None)?;
        let list = parse_items(base, token, &body);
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
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = format!(
            "{MAIN_URL}/Items?limit=100&recursive=true&includeItemTypes=Movie,Series&searchTerm={q}"
        );
        let body = host::http_get(&url)?;
        Ok(parse_items(MAIN_URL, "", &body))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let cfg: Value = serde_json::from_str(url).unwrap_or(Value::Null);
        let base = cfg
            .get("base")
            .and_then(|v| v.as_str())
            .unwrap_or(MAIN_URL)
            .trim_end_matches('/');
        let token = cfg.get("token").and_then(|v| v.as_str()).unwrap_or("");
        let id = cfg.get("id").and_then(|v| v.as_str()).unwrap_or(url);
        let item_type = cfg.get("type").and_then(|v| v.as_str()).unwrap_or("Movie");

        let detail_url = format!("{base}/Items/{id}?api_key={token}");
        let body = host::http_request("GET", &detail_url, Some(auth_headers(token)), None)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

        let title = val
            .get("Name")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let plot = val
            .get("Overview")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let year = val
            .get("ProductionYear")
            .and_then(|v| v.as_i64())
            .map(|y| y as i32);
        let poster = Some(format!("{base}/Items/{id}/Images/Primary?api_key={token}"));

        if item_type != "Series" {
            let ep_data = serde_json::json!({
                "base": base,
                "token": token,
                "id": id,
            })
            .to_string();
            return Ok(LoadResponse {
                name: title.clone(),
                url: url.into(),
                api_name: NAME.into(),
                tv_type: "Movie".into(),
                plot,
                poster_url: poster,
                year,
                episodes: vec![Episode {
                    data: ep_data,
                    name: Some(title),
                    season: Some(1),
                    episode: Some(1),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }

        let mut episodes = Vec::new();
        let eps_url = format!("{base}/Shows/{id}/Episodes?api_key={token}");
        if let Ok(eps_body) =
            host::http_request("GET", &eps_url, Some(auth_headers(token)), None)
        {
            if let Ok(eps_val) = serde_json::from_str::<Value>(&eps_body) {
                if let Some(arr) = eps_val.get("Items").and_then(|v| v.as_array()) {
                    for (idx, ep) in arr.iter().enumerate() {
                        let Some(ep_id) = ep.get("Id").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        let ep_name = ep
                            .get("Name")
                            .and_then(|v| v.as_str())
                            .map(str::to_string);
                        let season = ep
                            .get("ParentIndexNumber")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(1) as u32;
                        let ep_num = ep
                            .get("IndexNumber")
                            .and_then(|v| v.as_u64())
                            .unwrap_or((idx + 1) as u64) as u32;
                        let ep_data = serde_json::json!({
                            "base": base,
                            "token": token,
                            "id": ep_id,
                        })
                        .to_string();
                        episodes.push(Episode {
                            data: ep_data,
                            name: ep_name,
                            season: Some(season),
                            episode: Some(ep_num),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "TvSeries".into(),
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let cfg: Value = serde_json::from_str(data).unwrap_or(Value::Null);
        let base = cfg
            .get("base")
            .and_then(|v| v.as_str())
            .unwrap_or(MAIN_URL)
            .trim_end_matches('/');
        let token = cfg.get("token").and_then(|v| v.as_str()).unwrap_or("");
        let id = cfg.get("id").and_then(|v| v.as_str()).unwrap_or(data);

        let info_url = format!("{base}/Items/{id}/PlaybackInfo?api_key={token}");
        let mut headers = auth_headers(token);
        headers.insert("Content-Type".into(), "application/json".into());
        let body = host::http_request("POST", &info_url, Some(headers), Some("{}"))?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

        let mut links = Vec::new();
        if let Some(sources) = val.get("MediaSources").and_then(|v| v.as_array()) {
            for src in sources {
                let source_id = src.get("Id").and_then(|v| v.as_str()).unwrap_or(id);
                let container = src
                    .get("Container")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mkv");
                let stream_url = if let Some(direct) = src
                    .get("DirectStreamUrl")
                    .or_else(|| src.get("TranscodingUrl"))
                    .and_then(|v| v.as_str())
                {
                    fix_url(base, direct)
                } else {
                    format!(
                        "{base}/Videos/{id}/stream.{container}?Static=true&mediaSourceId={source_id}&api_key={token}"
                    )
                };
                let name = src
                    .get("Name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Direct Play")
                    .to_string();
                let is_m3u8 = stream_url.contains(".m3u8");
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name,
                    url: stream_url,
                    referer: format!("{base}/"),
                    quality: 1080,
                    is_m3u8,
                    ..Default::default()
                });
            }
        }
        Ok(links)
    }
}

export_provider!(Jellyfin);
