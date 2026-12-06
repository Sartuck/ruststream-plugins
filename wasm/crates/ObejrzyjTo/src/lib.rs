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
        let is_series = item.get("is_series").and_then(|v| v.as_bool()).unwrap_or(false);
        Some(SearchResponse {
            name: title,
            url: format!("{MAIN_URL}/titles/{id}"),
            api_name: NAME.into(),
            tv_type: if is_series { "TvSeries" } else { "Movie" }.into(),
            poster_url: poster,
            ..Default::default()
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
                is_horizontal_images: false,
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

        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
            plot,
            poster_url: poster,
            episodes: vec![Episode {
                data: api_url,
                name: Some(title),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let body = host::http_get(data)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut links = Vec::new();
        if let Some(videos) = val.get("title").and_then(|t| t.get("videos")).and_then(|v| v.as_array()) {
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
