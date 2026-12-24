use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://gotaku.to";
const NAME: &str = "Gotaku";

#[derive(Default)]
pub struct Gotaku;

fn api_headers(referer: &str) -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Referer".into(), referer.into());
    h.insert("Origin".into(), MAIN_URL.into());
    h.insert("Accept".into(), "application/json, */*".into());
    h
}

fn map_type(fmt: Option<&str>) -> &'static str {
    match fmt.unwrap_or("").to_ascii_uppercase().as_str() {
        "MOVIE" => "AnimeMovie",
        "OVA" | "ONA" | "SPECIAL" => "OVA",
        _ => "Anime",
    }
}

fn parse_titles(json_str: &str) -> (Vec<SearchResponse>, bool) {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return (vec![], false);
    };
    let Some(arr) = val.get("data").and_then(|v| v.as_array()) else {
        return (vec![], false);
    };
    let list = arr
        .iter()
        .filter_map(|item| {
            let slug = item.get("id").and_then(|v| v.as_str())?;
            let title = item.get("name").and_then(|v| v.as_str())?.to_string();
            let poster = item
                .get("poster_url")
                .and_then(|v| v.as_str())
                .map(|s| fix_url(MAIN_URL, s));
            let tv_type = map_type(item.get("format").and_then(|v| v.as_str()));
            Some(SearchResponse {
                name: title,
                url: format!("{MAIN_URL}/title/{slug}"),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect();
    let has_next = val
        .get("meta")
        .and_then(|m| m.get("has_more").or_else(|| m.get("hasNext")))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    (list, has_next)
}

impl Provider for Gotaku {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Trending This Week".into(),
                    data: "sort=trending_week".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "sort=popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Recently Updated".into(),
                    data: "sort=latest".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Rated".into(),
                    data: "sort=rating".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "format=MOVIE".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Action".into(),
                    data: "genre=Action".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Romance".into(),
                    data: "genre=Romance".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let query = if req.data.is_empty() {
            "sort=trending_week"
        } else {
            req.data.as_str()
        };
        let url = format!("{MAIN_URL}/api/v1/titles?limit=28&page={page}&{query}");
        let referer = format!("{MAIN_URL}/browse?{query}");
        let body = host::http_request("GET", &url, Some(api_headers(&referer)), None)?;
        let (list, has_next) = parse_titles(&body);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Trending This Week".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = format!("{MAIN_URL}/api/v1/titles?limit=28&page={page}&q={q}");
        let referer = format!("{MAIN_URL}/browse?q={q}");
        let body = host::http_request("GET", &url, Some(api_headers(&referer)), None)?;
        let (list, _) = parse_titles(&body);
        Ok(list)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let slug = url
            .trim_end_matches('/')
            .split('?')
            .next()
            .unwrap_or_default()
            .rsplit('/')
            .next()
            .unwrap_or_default();
        let referer = format!("{MAIN_URL}/title/{slug}");
        let detail_url = format!("{MAIN_URL}/api/v1/titles/{slug}");
        let body = host::http_request("GET", &detail_url, Some(api_headers(&referer)), None)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let title_obj = val
            .get("data")
            .and_then(|d| d.get("title"))
            .unwrap_or(&Value::Null);

        let name = title_obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let poster = title_obj
            .get("poster_url")
            .and_then(|v| v.as_str())
            .map(|s| fix_url(MAIN_URL, s));
        let plot = title_obj
            .get("synopsis")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let year = title_obj
            .get("year")
            .and_then(|v| v.as_i64())
            .map(|n| n as i32);
        let tv_type = map_type(title_obj.get("format").and_then(|v| v.as_str()));

        let mut episodes = Vec::new();
        let eps_url = format!("{MAIN_URL}/api/v1/titles/{slug}/episodes");
        if let Ok(eps_body) =
            host::http_request("GET", &eps_url, Some(api_headers(&referer)), None)
        {
            if let Ok(eps_val) = serde_json::from_str::<Value>(&eps_body) {
                if let Some(arr) = eps_val.get("data").and_then(|d| d.as_array()) {
                    for (idx, ep) in arr.iter().enumerate() {
                        let Some(ep_id) = ep.get("id").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        let ep_num = ep
                            .get("number")
                            .and_then(|v| v.as_f64())
                            .map(|n| n as u32)
                            .unwrap_or((idx + 1) as u32);
                        let ep_name = ep
                            .get("name")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                        let data = serde_json::json!({
                            "slug": slug,
                            "epId": ep_id,
                        })
                        .to_string();
                        episodes.push(Episode {
                            data,
                            name: ep_name,
                            season: Some(1),
                            episode: Some(ep_num),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        if episodes.is_empty() {
            let total = title_obj
                .get("episodes")
                .and_then(|e| e.get("total").or_else(|| e.get("latest_sub")))
                .and_then(|v| v.as_u64())
                .unwrap_or(1);
            for i in 1..=total {
                let data = serde_json::json!({
                    "slug": slug,
                    "epId": i.to_string(),
                })
                .to_string();
                episodes.push(Episode {
                    data,
                    name: Some(format!("Episode {i}")),
                    season: Some(1),
                    episode: Some(i as u32),
                    ..Default::default()
                });
            }
        }

        Ok(with_details(LoadResponse {
            name,
            url: referer,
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
        let parsed: Value = serde_json::from_str(data).unwrap_or(Value::Null);
        let slug = parsed.get("slug").and_then(|v| v.as_str()).unwrap_or("");
        let ep_id = parsed
            .get("epId")
            .and_then(|v| v.as_str())
            .unwrap_or(data);
        if ep_id.is_empty() {
            return Ok(vec![]);
        }
        let referer = format!("{MAIN_URL}/title/{slug}?ep={ep_id}");
        let mut links = Vec::new();
        for kind in ["soft_sub", "hard_sub", "dub"] {
            let url = format!("{MAIN_URL}/api/v1/episodes/{ep_id}/embed?type={kind}");
            if let Ok(body) =
                host::http_request("GET", &url, Some(api_headers(&referer)), None)
            {
                if let Ok(val) = serde_json::from_str::<Value>(&body) {
                    if let Some(embed_url) = val
                        .get("data")
                        .and_then(|d| d.get("url").or_else(|| d.get("embed_url")))
                        .or_else(|| val.get("url"))
                        .and_then(|v| v.as_str())
                    {
                        let u = fix_url(MAIN_URL, embed_url);
                        if !u.is_empty() {
                            links.push(ExtractorLink {
                                source: NAME.into(),
                                name: format!("{NAME} ({kind})"),
                                url: u.clone(),
                                referer: referer.clone(),
                                quality: 1080,
                                is_m3u8: u.contains(".m3u8"),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }
        Ok(label_links(links))
    }
}

export_provider!(Gotaku);
