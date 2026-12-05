use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://admin.xon.quest/apis";
const NAME: &str = "Xon";

#[derive(Default)]
pub struct XonProvider;

fn show_to_search(show: &Value) -> Option<SearchResponse> {
    let id = show.get("id")?.as_u64()?;
    let title = show.get("name")?.as_str()?.to_string();
    let poster = show
        .get("poster")
        .or_else(|| show.get("image"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    Some(SearchResponse {
        name: title,
        url: format!("{MAIN_URL}/nzgetshows.php?show_id={id}"),
        api_name: NAME.into(),
        tv_type: "TvSeries".into(),
        poster_url: poster,
        ..Default::default()
    })
}

impl Provider for XonProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Cartoon".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, _page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let body = host::http_get(&format!("{MAIN_URL}/nzgetshows.php"))?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let shows = val
            .get("shows")
            .and_then(|v| v.as_array())
            .or_else(|| val.as_array())
            .cloned()
            .unwrap_or_default();

        let filter_lang = if req.data.contains("hindi") {
            Some("hindi")
        } else if req.data.contains("tamil") {
            Some("tamil")
        } else if req.data.contains("telugu") {
            Some("telugu")
        } else if req.data.contains("english") {
            Some("english")
        } else {
            None
        };

        let list: Vec<SearchResponse> = shows
            .iter()
            .filter(|s| {
                if let Some(lang) = filter_lang {
                    let s_lang = s
                        .get("language_name")
                        .or_else(|| s.get("language"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    s_lang.contains(lang)
                } else {
                    true
                }
            })
            .filter_map(show_to_search)
            .collect();

        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Trending Shows".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: false,
            }],
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = query.trim().to_ascii_lowercase();
        let body = host::http_get(&format!("{MAIN_URL}/nzgetshows.php"))?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let shows = val
            .get("shows")
            .and_then(|v| v.as_array())
            .or_else(|| val.as_array())
            .cloned()
            .unwrap_or_default();

        Ok(shows
            .iter()
            .filter(|s| {
                let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let desc = s
                    .get("description")
                    .or_else(|| s.get("des"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                name.to_ascii_lowercase().contains(&q) || desc.to_ascii_lowercase().contains(&q)
            })
            .filter_map(show_to_search)
            .collect())
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let show_id: u64 = url
            .split("show_id=")
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        let shows_body = host::http_get(&format!("{MAIN_URL}/nzgetshows.php"))?;
        let shows_val: Value = serde_json::from_str(&shows_body).unwrap_or(Value::Null);

        let show = shows_val
            .get("shows")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|s| s.get("id").and_then(|v| v.as_u64()) == Some(show_id))
            })
            .cloned()
            .unwrap_or(Value::Null);

        let title = show
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let poster = show
            .get("poster")
            .or_else(|| show.get("image"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let plot = show
            .get("description")
            .or_else(|| show.get("des"))
            .and_then(|v| v.as_str())
            .map(str::to_string);

        let mut episodes = Vec::new();
        if let Ok(ep_body) = host::http_get(&format!("{MAIN_URL}/nzgetepisodes_v2.php")) {
            let ep_val: Value = serde_json::from_str(&ep_body).unwrap_or(Value::Null);
            if let Some(arr) = ep_val
                .get("episodes")
                .and_then(|v| v.as_array())
                .or_else(|| ep_val.as_array())
            {
                for (idx, ep) in arr.iter().enumerate() {
                    if ep.get("show_id").and_then(|v| v.as_u64()) != Some(show_id) {
                        continue;
                    }
                    let Some(media_url) = ep
                        .get("url")
                        .or_else(|| ep.get("video_url"))
                        .and_then(|v| v.as_str())
                    else {
                        continue;
                    };
                    let ep_num = ep
                        .get("episode_number")
                        .and_then(|v| v.as_u64())
                        .unwrap_or((idx + 1) as u64) as u32;
                    let ep_name = ep.get("name").and_then(|v| v.as_str()).map(str::to_string);
                    episodes.push(Episode {
                        data: media_url.into(),
                        name: ep_name,
                        season: Some(1),
                        episode: Some(ep_num),
                        ..Default::default()
                    });
                }
            }
        }

        if episodes.is_empty() {
            if let Some(movies) = shows_val.get("movies").and_then(|v| v.as_array()) {
                for m in movies {
                    if m.get("show_id").and_then(|v| v.as_u64()) == Some(show_id) {
                        if let Some(media_url) = m
                            .get("url")
                            .or_else(|| m.get("video_url"))
                            .and_then(|v| v.as_str())
                        {
                            episodes.push(Episode {
                                data: media_url.into(),
                                name: m.get("name").and_then(|v| v.as_str()).map(str::to_string),
                                season: Some(1),
                                episode: Some(1),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }

        let tv_type = if episodes.len() <= 1 {
            "Movie"
        } else {
            "TvSeries"
        };

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        if data.is_empty() {
            return Ok(vec![]);
        }
        Ok(vec![ExtractorLink {
            source: NAME.into(),
            name: NAME.into(),
            url: data.into(),
            referer: format!("{MAIN_URL}/"),
            quality: 720,
            is_m3u8: data.to_ascii_lowercase().contains(".m3u8"),
            ..Default::default()
        }])
    }
}

export_provider!(XonProvider);
