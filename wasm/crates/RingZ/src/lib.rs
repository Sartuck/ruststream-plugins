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
            let data = item.to_string();
            Some(SearchResponse {
                name: title,
                url: data,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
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
        }
    }

    fn get_main_page(&self, _page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "Nwm.json" } else { req.data.trim_start_matches('/') };
        let url = if path.starts_with("http") { path.to_string() } else { format!("{MAIN_URL}/{path}") };
        let body = host::http_get(&url)?;
        let tv_type = if path.contains("Nws") { "TvSeries" } else { "Movie" };
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Movies".into() } else { req.name },
                list: parse_items(&body, tv_type),
                is_horizontal_images: false,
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
        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
            plot,
            poster_url: poster,
            episodes: vec![Episode {
                data: url.into(),
                name: Some(title),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        })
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
