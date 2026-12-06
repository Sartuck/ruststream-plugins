use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://kisskh.is";
const NAME: &str = "Kisskh";

#[derive(Default)]
pub struct KisskhProvider;

fn parse_media_list(arr: &[Value]) -> Vec<SearchResponse> {
    arr.iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(|v| v.as_u64())?;
            let title = item.get("title").and_then(|v| v.as_str())?.to_string();
            let poster = item
                .get("thumbnail")
                .and_then(|v| v.as_str())
                .map(|p| fix_url(MAIN_URL, p));
            Some(SearchResponse {
                name: title,
                url: format!("{MAIN_URL}/api/DramaList/Drama/{id}?isq=false"),
                api_name: NAME.into(),
                tv_type: "AsianDrama".into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for KisskhProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["AsianDrama".into(), "Anime".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let query = if req.data.is_empty() {
            "&type=0&sub=0&country=0&status=0&order=2"
        } else {
            req.data.as_str()
        };
        let url = format!("{MAIN_URL}/api/DramaList/List?page={page}{query}");
        let body = host::http_get(&url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let list = val
            .get("data")
            .and_then(|v| v.as_array())
            .map(|a| parse_media_list(a))
            .unwrap_or_default();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/api/DramaList/Search?q={}&type=0", url_encode(query));
        let body = host::http_get(&url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let list = val.as_array().map(|a| parse_media_list(a)).unwrap_or_default();
        Ok(list)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let api_url = if url.contains("/api/DramaList/Drama/") {
            url.to_string()
        } else {
            let id = url
                .split("id=")
                .nth(1)
                .and_then(|s| s.split('&').next())
                .or_else(|| url.trim_end_matches('/').rsplit('/').next())
                .unwrap_or("0");
            format!("{MAIN_URL}/api/DramaList/Drama/{id}?isq=false")
        };
        let body = host::http_get(&api_url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Kisskh")
            .to_string();
        let plot = val.get("description").and_then(|v| v.as_str()).map(str::to_string);
        let poster = val
            .get("thumbnail")
            .and_then(|v| v.as_str())
            .map(|p| fix_url(MAIN_URL, p));

        let year = extract_year(&title);
        let season_num = parse_season_number(&title).unwrap_or(1);

        let mut episodes = Vec::new();
        if let Some(arr) = val.get("episodes").and_then(|v| v.as_array()) {
            for (idx, ep) in arr.iter().rev().enumerate() {
                let Some(ep_id) = ep.get("id").and_then(|v| v.as_u64()) else { continue };
                let num = ep
                    .get("number")
                    .and_then(|v| v.as_f64().map(|f| f as u32).or_else(|| v.as_u64().map(|u| u as u32)))
                    .unwrap_or((idx + 1) as u32);
                episodes.push(Episode {
                    data: format!("{MAIN_URL}/api/DramaList/Episode/{ep_id}.png?err=false&ts=&time=&kkey="),
                    name: Some(format!("Episode {num}")),
                    season: Some(season_num),
                    episode: Some(num),
                });
            }
        }
        sort_and_dedup_episodes(&mut episodes);

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "AsianDrama".into(),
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
        for key in ["Video", "ThirdParty"] {
            if let Some(u) = val.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                let full = fix_url(MAIN_URL, u);
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: key.into(),
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: full.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(KisskhProvider);
