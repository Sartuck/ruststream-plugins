use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://animepahe.si";
const NAME: &str = "AnimePahe";
const UA: &str = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";

#[derive(Default)]
pub struct AnimePahe;

fn pahe_get(url: &str) -> Result<String, String> {
    let mut h = HashMap::new();
    h.insert("User-Agent".into(), UA.into());
    h.insert("Referer".into(), format!("{MAIN_URL}/"));
    host::http_request("GET", url, Some(h), None)
}

fn map_pahe_type(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or_default().to_ascii_lowercase().as_str() {
        "movie" => "AnimeMovie",
        "ova" => "OVA",
        _ => "Anime",
    }
}

impl Provider for AnimePahe {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["AnimeMovie".into(), "Anime".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![MainPageRequest {
                name: "Latest Releases".into(),
                data: "api?m=airing".into(),
                horizontal_images: true,
            }],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let base = if req.data.is_empty() {
            format!("{MAIN_URL}/api?m=airing")
        } else {
            fix_url(MAIN_URL, &req.data)
        };
        let sep = if base.contains('?') { '&' } else { '?' };
        let url = format!("{base}{sep}page={page}");
        let body = pahe_get(&url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut list = Vec::new();
        if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
            for item in arr {
                let Some(title) = item.get("anime_title").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some(session) = item.get("anime_session").and_then(|v| v.as_str()) else {
                    continue;
                };
                let poster = item
                    .get("snapshot")
                    .and_then(|v| v.as_str())
                    .map(|s| fix_url(MAIN_URL, s));
                let tv_type = map_pahe_type(item.get("type").and_then(|v| v.as_str()));
                list.push(SearchResponse {
                    name: title.into(),
                    url: format!("{MAIN_URL}/anime/{session}"),
                    api_name: NAME.into(),
                    tv_type: tv_type.into(),
                    poster_url: poster,
                    ..Default::default()
                });
            }
        }
        let last_page = val.get("last_page").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Latest Releases".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: page < last_page,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/api?m=search&l=8&q={}", url_encode(query));
        let body = pahe_get(&url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut out = Vec::new();
        if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
            for item in arr {
                let Some(title) = item.get("title").and_then(|v| v.as_str()) else {
                    continue;
                };
                let Some(session) = item.get("session").and_then(|v| v.as_str()) else {
                    continue;
                };
                let poster = item
                    .get("poster")
                    .and_then(|v| v.as_str())
                    .map(|s| fix_url(MAIN_URL, s));
                let year = item.get("year").and_then(|v| v.as_i64()).map(|y| y as i32);
                let tv_type = map_pahe_type(item.get("type").and_then(|v| v.as_str()));
                out.push(SearchResponse {
                    name: title.into(),
                    url: format!("{MAIN_URL}/anime/{session}"),
                    api_name: NAME.into(),
                    tv_type: tv_type.into(),
                    poster_url: poster,
                    year,
                    ..Default::default()
                });
            }
        }
        Ok(out)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = pahe_get(url)?;
        let title = select_first(&html, ".title-wrapper h1 span", None)
            .or_else(|| select_first(&html, "h1", None))
            .unwrap_or_else(|| "Anime".into());
        let poster = select_first(&html, ".anime-poster img", Some("data-src"))
            .or_else(|| select_first(&html, ".anime-poster img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, ".anime-synopsis", None);

        let session = url
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default();

        let info_text = select_first(&html, ".anime-info", None)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let tv_type = if info_text.contains("type: movie") {
            "AnimeMovie"
        } else if info_text.contains("type: ova") {
            "OVA"
        } else {
            "Anime"
        };

        let mut episodes = Vec::new();
        let mut cur_page = 1u32;
        let mut last_page = 1u32;
        while cur_page <= last_page && cur_page <= 50 {
            let rel_url = format!("{MAIN_URL}/api?m=release&id={session}&sort=episode_asc&page={cur_page}");
            let Ok(rel_body) = pahe_get(&rel_url) else {
                break;
            };
            let Ok(val) = serde_json::from_str::<Value>(&rel_body) else {
                break;
            };
            last_page = val.get("last_page").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
            let Some(arr) = val.get("data").and_then(|v| v.as_array()) else {
                break;
            };
            if arr.is_empty() {
                break;
            }
            for (idx, ep) in arr.iter().enumerate() {
                let Some(ep_sess) = ep.get("session").and_then(|v| v.as_str()) else {
                    continue;
                };
                let num = ep
                    .get("episode")
                    .and_then(|v| v.as_u64())
                    .unwrap_or((episodes.len() + idx + 1) as u64) as u32;
                let ep_title = ep
                    .get("title")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                episodes.push(Episode {
                    data: format!("{MAIN_URL}/play/{session}/{ep_sess}"),
                    name: ep_title,
                    season: Some(1),
                    episode: Some(num),
                    ..Default::default()
                });
            }
            cur_page += 1;
        }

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
        let html = pahe_get(data)?;
        let mut links = Vec::new();
        for kwik_url in select_all(&html, "button[data-src]", Some("data-src")) {
            if kwik_url.contains("kwik") {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Kwik".into(),
                    url: kwik_url,
                    referer: data.into(),
                    quality: 1080,
                    is_m3u8: false,
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(AnimePahe);
