use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://dataapi.yomoviesapk.com";
const NAME: &str = "RingZ";

#[derive(Default)]
pub struct RingZ;

fn parse_items(json_str: &str, tv_type: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let arr = val.as_array().or_else(|| val.get("data").and_then(|v| v.as_array()));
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
            let poster = item
                .get("poster")
                .or_else(|| item.get("image"))
                .and_then(|v| v.as_str())
                .map(|s| fix_url(MAIN_URL, s));
            let resolved_type = detect_tv_type(&title, "", tv_type);
            let data = item.to_string();
            Some(SearchResponse {
                name: title,
                url: data,
                api_name: NAME.into(),
                tv_type: resolved_type,
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for RingZ {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into(), "Cartoon".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Movies".into(),
                    data: "Nwm.json".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "TV Series".into(),
                    data: "Nws.json".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "lstanime.json".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, _page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "Nwm.json" } else { req.data.trim_start_matches('/') };
        let url = if path.starts_with("http") { path.to_string() } else { format!("{MAIN_URL}/{path}") };
        let body = host::http_get(&url)?;
        let tv_type = if path.contains("Nws") {
            "TvSeries"
        } else if path.to_ascii_lowercase().contains("anime") {
            "Anime"
        } else {
            "Movie"
        };
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Movies".into() } else { req.name },
                list: parse_items(&body, tv_type),
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = query.to_ascii_lowercase();
        let mut out = Vec::new();
        for (ep, tt) in [("Nwm.json", "Movie"), ("Nws.json", "TvSeries"), ("lstanime.json", "Anime")] {
            if let Ok(body) = host::http_get(&format!("{MAIN_URL}/{ep}")) {
                for item in parse_items(&body, tt) {
                    if item.name.to_ascii_lowercase().contains(&q) {
                        out.push(item);
                    }
                }
            }
        }
        Ok(out)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let val: Value = serde_json::from_str(url).unwrap_or(Value::Null);
        let title = val.get("title").or_else(|| val.get("name")).and_then(|v| v.as_str()).unwrap_or("Title").to_string();
        let poster = val.get("poster").or_else(|| val.get("image")).and_then(|v| v.as_str()).map(str::to_string);
        let plot = val.get("description").or_else(|| val.get("plot")).and_then(|v| v.as_str()).map(str::to_string);
        let year = val.get("year").and_then(|v| v.as_i64()).map(|y| y as i32)
            .or_else(|| extract_year(&title));

        let mut episodes = Vec::new();
        if let Some(seasons) = val.get("seasons").and_then(|v| v.as_array()) {
            for (s_idx, s) in seasons.iter().enumerate() {
                let s_num = s.get("season").or_else(|| s.get("number")).and_then(|v| v.as_u64()).unwrap_or((s_idx + 1) as u64) as u32;
                if let Some(eps) = s.get("episodes").and_then(|v| v.as_array()) {
                    for (e_idx, ep) in eps.iter().enumerate() {
                        let e_num = ep.get("episode").or_else(|| ep.get("number")).and_then(|v| v.as_u64()).unwrap_or((e_idx + 1) as u64) as u32;
                        let ep_name = ep.get("title").or_else(|| ep.get("name")).and_then(|v| v.as_str()).map(str::to_string);
                        episodes.push(Episode {
                            data: ep.to_string(),
                            name: ep_name.or_else(|| Some(format!("S{s_num:02}E{e_num:02}"))),
                            season: Some(s_num),
                            episode: Some(e_num),
                            ..Default::default()
                        });
                    }
                }
            }
        } else if let Some(eps) = val.get("episodes").and_then(|v| v.as_array()) {
            for (e_idx, ep) in eps.iter().enumerate() {
                let s_num = ep.get("season").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                let e_num = ep.get("episode").or_else(|| ep.get("number")).and_then(|v| v.as_u64()).unwrap_or((e_idx + 1) as u64) as u32;
                let ep_name = ep.get("title").or_else(|| ep.get("name")).and_then(|v| v.as_str()).map(str::to_string);
                episodes.push(Episode {
                    data: ep.to_string(),
                    name: ep_name.or_else(|| Some(format!("S{s_num:02}E{e_num:02}"))),
                    season: Some(s_num),
                    episode: Some(e_num),
                    ..Default::default()
                });
            }
        }

        let is_series = !episodes.is_empty()
            || val.get("type").and_then(|v| v.as_str()).map(|t| t.eq_ignore_ascii_case("series") || t.eq_ignore_ascii_case("tv")).unwrap_or(false);
        let tv_type = if is_series {
            detect_tv_type(&title, "", "TvSeries")
        } else {
            detect_tv_type(&title, "", "Movie")
        };

        if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        } else {
            sort_and_dedup_episodes(&mut episodes);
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
        let val: Value = serde_json::from_str(data).unwrap_or(Value::Null);
        let mut links = Vec::new();
        for key in ["url", "link", "stream", "1080p", "720p", "480p"] {
            if let Some(u) = val.get(key).and_then(|v| v.as_str()) {
                if u.starts_with("http") {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: key.into(),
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

export_provider!(RingZ);
