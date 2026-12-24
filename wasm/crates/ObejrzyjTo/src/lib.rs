use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://www.obejrzyj.to";
const NAME: &str = "ObejrzyjTo";

#[derive(Default)]
pub struct ObejrzyjTo;

fn parse_titles(json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else { return vec![] };
    let arr = val.get("pagination").and_then(|p| p.get("data")).and_then(|v| v.as_array())
        .or_else(|| val.get("results").and_then(|v| v.as_array()))
        .or_else(|| val.get("data").and_then(|v| v.as_array()));
    let Some(items) = arr else { return vec![] };
    items.iter().filter_map(|item| {
        let title = item.get("name").or_else(|| item.get("title")).and_then(|v| v.as_str())?.to_string();
        let id = item.get("id").map(|v| v.to_string().trim_matches('"').to_string())?;
        let poster = item.get("poster").and_then(|v| v.as_str()).map(|s| fix_url(MAIN_URL, s));
        let is_series = item
            .get("is_series")
            .and_then(|v| v.as_bool())
            .unwrap_or_else(|| {
                item.get("type")
                    .and_then(|v| v.as_str())
                    .map(|t| t.eq_ignore_ascii_case("series") || t.eq_ignore_ascii_case("tv"))
                    .unwrap_or(false)
            });
        let year = item.get("year").and_then(|v| v.as_i64()).map(|y| y as i32)
            .or_else(|| extract_year(&title));
        Some(SearchResponse {
            name: title,
            url: format!("{MAIN_URL}/titles/{id}"),
            api_name: NAME.into(),
            tv_type: if is_series { "TvSeries" } else { "Movie" }.into(),
            poster_url: poster,
            quality: None,
            year,
        })
    }).collect()
}

impl Provider for ObejrzyjTo {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "pl".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Now Playing".into(),
                    data: "api/v1/channel/now-playing".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular Movies".into(),
                    data: "api/v1/channel/popular-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular TV".into(),
                    data: "api/v1/channel/popular-tv".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Rated".into(),
                    data: "api/v1/channel/top-rated-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Trending".into(),
                    data: "api/v1/channel/trending".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "api/v1/channel/now-playing" } else { req.data.trim_start_matches('/') };
        let url = format!("{MAIN_URL}/{path}?page={page}");
        let body = host::http_get(&url)?;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Now Playing".into() } else { req.name },
                list: parse_titles(&body),
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/api/v1/search/{}?page={page}", url_encode(query));
        let body = host::http_get(&url)?;
        Ok(parse_titles(&body))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let id = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let api_url = format!("{MAIN_URL}/api/v1/titles/{id}?load=images,genres,seasons");
        let body = host::http_get(&api_url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let t = val.get("title").unwrap_or(&val);
        let title = t.get("name").and_then(|v| v.as_str()).unwrap_or("Title").to_string();
        let poster = t.get("poster").and_then(|v| v.as_str()).map(|s| fix_url(MAIN_URL, s));
        let plot = t.get("description").and_then(|v| v.as_str()).map(str::to_string);
        let year = t.get("year").and_then(|v| v.as_i64()).map(|y| y as i32)
            .or_else(|| extract_year(&title));
        let is_series = t.get("is_series").and_then(|v| v.as_bool()).unwrap_or(false);

        let mut episodes = Vec::new();
        if is_series {
            if let Some(seasons) = t.get("seasons").and_then(|v| v.as_array()) {
                for s in seasons {
                    let s_num = s.get("number").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                    let s_url = format!("{MAIN_URL}/api/v1/titles/{id}/seasons/{s_num}");
                    if let Ok(s_body) = host::http_get(&s_url) {
                        if let Ok(s_val) = serde_json::from_str::<Value>(&s_body) {
                            let eps_arr = s_val
                                .get("episodes")
                                .or_else(|| s_val.get("pagination").and_then(|p| p.get("data")))
                                .and_then(|v| v.as_array());
                            if let Some(eps) = eps_arr {
                                for (idx, ep) in eps.iter().enumerate() {
                                    let ep_num = ep
                                        .get("episode_number")
                                        .or_else(|| ep.get("number"))
                                        .and_then(|v| v.as_u64())
                                        .unwrap_or((idx + 1) as u64) as u32;
                                    let ep_name = ep
                                        .get("name")
                                        .and_then(|v| v.as_str())
                                        .map(str::to_string)
                                        .or_else(|| Some(format!("S{s_num:02}E{ep_num:02}")));
                                    episodes.push(Episode {
                                        data: format!("{MAIN_URL}/api/v1/titles/{id}/seasons/{s_num}/episodes/{ep_num}?load=videos"),
                                        name: ep_name,
                                        season: Some(s_num),
                                        episode: Some(ep_num),
                                        ..Default::default()
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        if episodes.is_empty() {
            episodes.push(Episode {
                data: api_url,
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
            tv_type: if is_series { "TvSeries".into() } else { "Movie".into() },
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let body = host::http_get(data)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut links = Vec::new();
        let videos = val
            .get("episode")
            .and_then(|e| e.get("videos"))
            .or_else(|| val.get("title").and_then(|t| t.get("videos")))
            .or_else(|| val.get("videos"))
            .and_then(|v| v.as_array());
        if let Some(videos) = videos {
            for v in videos {
                if let Some(src) = v.get("src").and_then(|s| s.as_str()) {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: v.get("name").and_then(|s| s.as_str()).unwrap_or("Stream").into(),
                        url: src.into(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 1080,
                        is_m3u8: src.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(ObejrzyjTo);
