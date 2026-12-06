use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://api3.dev-onetouchtv.com";
const NAME: &str = "OneTouchTV";

#[derive(Default)]
pub struct OneTouchTV;

fn parse_vod_list(json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else { return vec![] };
    let arr = val.get("data").and_then(|v| v.as_array()).or_else(|| val.as_array());
    let Some(items) = arr else { return vec![] };
    items.iter().filter_map(|item| {
        let title = item.get("title").or_else(|| item.get("name")).and_then(|v| v.as_str())?.to_string();
        let id = item.get("id").map(|v| v.to_string().trim_matches('"').to_string())?;
        let poster = item.get("image").or_else(|| item.get("poster")).and_then(|v| v.as_str()).map(|s| fix_url(MAIN_URL, s));
        Some(SearchResponse {
            name: title,
            url: format!("{MAIN_URL}/vod/{id}"),
            api_name: NAME.into(),
            tv_type: "AsianDrama".into(),
            poster_url: poster,
            ..Default::default()
        })
    }).collect()
}

impl Provider for OneTouchTV {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["AsianDrama".into(), "TvSeries".into(), "Movie".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "vod/filter?type=drama" } else { req.data.as_str() };
        let sep = if path.contains('?') { '&' } else { '?' };
        let url = format!("{MAIN_URL}/{path}{sep}page={page}");
        let body = host::http_get(&url)?;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Drama".into() } else { req.name },
                list: parse_vod_list(&body),
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/vod/search?page={page}&keyword={}", url_encode(query));
        let body = host::http_get(&url)?;
        Ok(parse_vod_list(&body))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let body = host::http_get(url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let data = val.get("data").unwrap_or(&val);
        let title = data.get("title").or_else(|| data.get("name")).and_then(|v| v.as_str()).unwrap_or("Drama").to_string();
        let poster = data.get("image").and_then(|v| v.as_str()).map(|s| fix_url(MAIN_URL, s));
        let plot = data.get("description").and_then(|v| v.as_str()).map(str::to_string);
        let year = data.get("year").and_then(|v| v.as_i64()).map(|y| y as i32)
            .or_else(|| extract_year(&title));
        let default_season = parse_season_number(&title).unwrap_or(1);
        let mut episodes = Vec::new();
        if let Some(eps) = data.get("episodes").and_then(|v| v.as_array()) {
            for (idx, ep) in eps.iter().enumerate() {
                let s_num = ep.get("season").and_then(|v| v.as_u64()).unwrap_or(default_season as u64) as u32;
                let ep_num = ep.get("episode").and_then(|v| v.as_u64()).unwrap_or((idx + 1) as u64) as u32;
                let ep_id = ep.get("id").map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_default();
                let ep_name = ep.get("title").or_else(|| ep.get("name")).and_then(|v| v.as_str()).map(str::to_string);
                episodes.push(Episode {
                    data: format!("{url}/episodes/{ep_id}"),
                    name: ep_name.or_else(|| Some(format!("Episode {ep_num}"))),
                    season: Some(s_num),
                    episode: Some(ep_num),
                });
            }
        }
        let is_movie = data.get("type").and_then(|v| v.as_str()).map(|t| t.eq_ignore_ascii_case("movie")).unwrap_or(false)
            || episodes.len() <= 1 && url.contains("/movie");
        sort_and_dedup_episodes(&mut episodes);
        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: if is_movie { "Movie".into() } else { "AsianDrama".into() },
            plot,
            poster_url: poster,
            year,
            episodes,
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let body = host::http_get(data)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut links = Vec::new();
        if let Some(arr) = val.get("sources").or_else(|| val.get("data")).and_then(|v| v.as_array()) {
            for s in arr {
                if let Some(u) = s.get("url").or_else(|| s.get("file")).and_then(|v| v.as_str()) {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "Stream".into(),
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

export_provider!(OneTouchTV);
