use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;
use std::collections::HashMap;

const MAIN_URL: &str = "https://api.kartoons.to";
const SITE_URL: &str = "https://kartoons.to";
const NAME: &str = "Kartoons";

#[derive(Default)]
pub struct Kartoons;

fn api_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Origin".into(), SITE_URL.into());
    h.insert("Referer".into(), format!("{SITE_URL}/"));
    h.insert("Accept".into(), "application/json".into());
    h
}

fn parse_items(json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let arr = val
        .get("data")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array());
    let Some(items) = arr else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|item| {
            let title = item.get("title").and_then(|v| v.as_str())?.to_string();
            let slug = item.get("slug").and_then(|v| v.as_str())?;
            let kind = item
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("show");
            let tv_type = match kind.to_ascii_lowercase().as_str() {
                "movie" => "Movie",
                "anime" => "Anime",
                "series" | "tv" | "tvseries" => "TvSeries",
                _ => "Cartoon",
            };
            let is_movie = tv_type == "Movie";
            let url = if is_movie {
                format!("{MAIN_URL}/api/movies/{slug}")
            } else {
                format!("{MAIN_URL}/api/shows/{slug}")
            };
            let poster = item
                .get("image")
                .or_else(|| item.get("poster"))
                .or_else(|| item.get("thumbnail"))
                .and_then(|v| v.as_str())
                .map(|p| fix_url(SITE_URL, p));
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

impl Provider for Kartoons {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "Anime".into(), "Cartoon".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Shows".into(),
                    data: "api/shows".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "api/movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular Shows".into(),
                    data: "api/shows?sort=popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "api/shows?type=anime".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "api/shows"
        } else {
            req.data.trim_start_matches('/')
        };
        let sep = if path.contains('?') { '&' } else { '?' };
        let url = format!("{MAIN_URL}/{path}{sep}page={page}&limit=20");
        let body = host::http_request("GET", &url, Some(api_headers()), None)?;
        let list = parse_items(&body);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Shows".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!(
            "{MAIN_URL}/api/search/suggestions?q={}&limit=20",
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
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let poster = data
            .get("image")
            .or_else(|| data.get("poster"))
            .and_then(|v| v.as_str())
            .map(|p| fix_url(SITE_URL, p));
        let plot = data
            .get("description")
            .or_else(|| data.get("synopsis"))
            .and_then(|v| v.as_str())
            .map(str::to_string);

        let mut episodes = Vec::new();
        if let Some(seasons) = data.get("seasons").and_then(|v| v.as_array()) {
            for s in seasons {
                let s_num = s
                    .get("seasonNumber")
                    .or_else(|| s.get("number"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32;
                if let Some(eps) = s.get("episodes").and_then(|v| v.as_array()) {
                    for (idx, ep) in eps.iter().enumerate() {
                        let Some(ep_id) = ep.get("_id").or_else(|| ep.get("id")).and_then(|v| v.as_str()) else {
                            continue;
                        };
                        let e_num = ep
                            .get("episodeNumber")
                            .or_else(|| ep.get("number"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or((idx + 1) as u64) as u32;
                        let ep_name = ep.get("title").and_then(|v| v.as_str()).map(str::to_string);
                        episodes.push(Episode {
                            data: format!("{MAIN_URL}/api/shows/episode/{ep_id}/links"),
                            name: ep_name,
                            season: Some(s_num),
                            episode: Some(e_num),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        let kind = data.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let tv_type = if episodes.is_empty() {
            if let Some(id) = data.get("_id").or_else(|| data.get("id")).and_then(|v| v.as_str()) {
                episodes.push(Episode {
                    data: format!("{MAIN_URL}/api/movies/{id}/links"),
                    name: Some(title.clone()),
                    season: Some(1),
                    episode: Some(1),
                    ..Default::default()
                });
            }
            "Movie"
        } else if kind.eq_ignore_ascii_case("anime") {
            "Anime"
        } else {
            "Cartoon"
        };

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
        let body = host::http_request("GET", data, Some(api_headers()), None)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut links = Vec::new();
        let arr = val
            .get("data")
            .and_then(|d| d.get("links").or(Some(d)))
            .and_then(|v| v.as_array())
            .or_else(|| val.get("links").and_then(|v| v.as_array()));
        if let Some(items) = arr {
            for item in items {
                if let Some(u) = item
                    .get("url")
                    .or_else(|| item.get("link"))
                    .or_else(|| item.get("file"))
                    .and_then(|v| v.as_str())
                {
                    if u.starts_with("http") {
                        links.push(ExtractorLink {
                            source: NAME.into(),
                            name: item
                                .get("server")
                                .or_else(|| item.get("quality"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(NAME)
                                .into(),
                            url: u.into(),
                            referer: format!("{SITE_URL}/"),
                            quality: 720,
                            is_m3u8: u.contains(".m3u8"),
                            ..Default::default()
                        });
                    }
                }
            }
        }
        Ok(resolve_links_list(links, SITE_URL))
    }
}

export_provider!(Kartoons);
