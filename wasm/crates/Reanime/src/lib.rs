use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://reanime.cz";
const NAME: &str = "Reanime";

#[derive(Default)]
pub struct Reanime;

fn map_anime_type(raw: Option<&str>, default_type: &str) -> String {
    match raw.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("movie") | Some("animemovie") => "AnimeMovie".into(),
        Some("ova") => "OVA".into(),
        Some("tv") | Some("series") | Some("anime") | Some("ona") => "Anime".into(),
        _ => default_type.into(),
    }
}

fn parse_list(json_str: &str, default_type: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else { return vec![] };
    let arr = val.get("results").or_else(|| val.get("data")).and_then(|v| v.as_array()).or_else(|| val.as_array());
    let Some(items) = arr else { return vec![] };
    items.iter().filter_map(|item| {
        let title = item.get("title").or_else(|| item.get("name")).and_then(|v| v.as_str())?.to_string();
        let id = item.get("id").or_else(|| item.get("slug")).map(|v| v.to_string().trim_matches('"').to_string())?;
        let poster = item.get("poster").or_else(|| item.get("image")).and_then(|v| v.as_str()).map(|s| fix_url(MAIN_URL, s));
        let tv_type = map_anime_type(item.get("type").and_then(|v| v.as_str()), default_type);
        Some(SearchResponse {
            name: title,
            url: format!("{MAIN_URL}/anime/{id}"),
            api_name: NAME.into(),
            tv_type,
            poster_url: poster,
            ..Default::default()
        })
    }).collect()
}

impl Provider for Reanime {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["AnimeMovie".into(), "Anime".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Trending".into(),
                    data: "api/v1/anime/trending".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "api/v1/anime/popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Latest".into(),
                    data: "api/v1/anime/latest".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "api/v1/anime/movies".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "api/v1/anime/trending" } else { req.data.trim_start_matches('/') };
        let sep = if path.contains('?') { '&' } else { '?' };
        let url = format!("{MAIN_URL}/{path}{sep}page={page}");
        let body = host::http_get(&url)?;
        let default_type = if path.contains("movie") { "AnimeMovie" } else { "Anime" };
        let list = parse_list(&body, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Trending".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/api/v1/anime/search?q={}&page={page}", url_encode(query));
        let body = host::http_get(&url)?;
        Ok(parse_list(&body, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let id = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let body = host::http_get(&format!("{MAIN_URL}/api/v1/anime/{id}"))?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let data = val.get("data").unwrap_or(&val);
        let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("Anime").to_string();
        let poster = data.get("poster").or_else(|| data.get("image")).and_then(|v| v.as_str()).map(|s| fix_url(MAIN_URL, s));
        let plot = data.get("description").and_then(|v| v.as_str()).map(str::to_string);
        let mut episodes = Vec::new();
        if let Some(eps) = data.get("episodes").and_then(|v| v.as_array()) {
            for (idx, ep) in eps.iter().enumerate() {
                let s_num = ep.get("season").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                let num = ep.get("number").or_else(|| ep.get("episode")).and_then(|v| v.as_u64()).unwrap_or((idx + 1) as u64) as u32;
                let ep_id = ep.get("id").map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_else(|| num.to_string());
                let ep_name = ep.get("title").or_else(|| ep.get("name")).and_then(|v| v.as_str()).map(str::to_string);
                episodes.push(Episode {
                    data: format!("{MAIN_URL}/api/v1/episode/{ep_id}/sources"),
                    name: ep_name.or_else(|| Some(format!("Episode {num}"))),
                    season: Some(s_num),
                    episode: Some(num),
                    ..Default::default()
                });
            }
        }
        sort_and_dedup_episodes(&mut episodes);
        let tv_type = map_anime_type(data.get("type").and_then(|v| v.as_str()), "Anime");
        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type,
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let body = host::http_get(data)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut links = Vec::new();
        if let Some(arr) = val.get("sources").or_else(|| val.get("data")).and_then(|v| v.as_array()) {
            for s in arr {
                if let Some(u) = s.get("url").and_then(|v| v.as_str()) {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: s.get("quality").and_then(|v| v.as_str()).unwrap_or("Stream").into(),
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

export_provider!(Reanime);
