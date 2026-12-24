use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://anikage.cc";
const NAME: &str = "Anikage";

#[derive(Default)]
pub struct Anikage;

fn map_format(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or_default().to_ascii_uppercase().as_str() {
        "MOVIE" => "AnimeMovie",
        "OVA" => "OVA",
        _ => "Anime",
    }
}

fn parse_browse(json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let arr = val
        .get("results")
        .or_else(|| val.get("data"))
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array());
    let Some(items) = arr else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|item| {
            let title = item
                .get("title")
                .and_then(|t| t.get("english").or_else(|| t.get("romaji")).or(Some(t)))
                .and_then(|v| v.as_str())?
                .to_string();
            let slug = item
                .get("slug")
                .or_else(|| item.get("id"))
                .and_then(|v| v.as_str())?;
            let poster = item
                .get("coverImage")
                .or_else(|| item.get("poster"))
                .or_else(|| item.get("image"))
                .and_then(|v| v.as_str())
                .map(|s| fix_url(MAIN_URL, s));
            let tv_type = map_format(
                item.get("format")
                    .or_else(|| item.get("type"))
                    .and_then(|v| v.as_str()),
            );
            Some(SearchResponse {
                name: title,
                url: format!("{MAIN_URL}/anime/{slug}"),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Anikage {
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
                    data: "api/media/anime/browse?sort=trending&limit=25&adult=true".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "api/media/anime/browse?sort=popularity&limit=25&adult=true".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Rated".into(),
                    data: "api/media/anime/browse?sort=score&limit=25&adult=true".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Latest Updated".into(),
                    data: "api/media/anime/browse?sort=updated&limit=25&adult=true".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime Movies".into(),
                    data: "api/media/anime/browse?format=MOVIE&sort=popularity&limit=25&adult=true".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let base = if req.data.is_empty() {
            format!("{MAIN_URL}/api/media/anime/browse?sort=trending&limit=25&adult=true")
        } else {
            fix_url(MAIN_URL, &req.data)
        };
        let sep = if base.contains('?') { '&' } else { '?' };
        let endpoint = format!("{base}{sep}page={page}");
        let body = host::http_get(&endpoint)?;
        let list = parse_browse(&body);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Trending".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!(
            "{MAIN_URL}/api/media/anime/browse?q={}&sort=popularity&page={page}&limit=25&adult=true",
            url_encode(query)
        );
        let body = host::http_get(&url)?;
        Ok(parse_browse(&body))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let slug = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let info_json = host::http_get(&format!("{MAIN_URL}/api/media/anime/{slug}"))?;
        let eps_json = host::http_get(&format!("{MAIN_URL}/api/media/anime/{slug}/episodes"))?;

        let info_val: Value = serde_json::from_str(&info_json).unwrap_or(Value::Null);
        let title = info_val
            .get("title")
            .and_then(|t| t.get("english").or_else(|| t.get("romaji")).or(Some(t)))
            .and_then(|v| v.as_str())
            .unwrap_or("Anime")
            .to_string();
        let poster = info_val
            .get("coverImage")
            .or_else(|| info_val.get("image"))
            .and_then(|v| v.as_str())
            .map(|s| fix_url(MAIN_URL, s));
        let plot = info_val
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::to_string);

        let mut episodes = Vec::new();
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&eps_json) {
            for (idx, ep) in arr.iter().enumerate() {
                let num = ep.get("number").and_then(|v| v.as_u64()).unwrap_or((idx + 1) as u64) as u32;
                let ep_title = ep.get("title").and_then(|v| v.as_str()).map(str::to_string);
                episodes.push(Episode {
                    data: format!("{MAIN_URL}/api/media/anime/{slug}/episodes/{num}"),
                    name: ep_title,
                    season: Some(1),
                    episode: Some(num),
                    ..Default::default()
                });
            }
        }

        let tv_type = map_format(
            info_val
                .get("format")
                .or_else(|| info_val.get("type"))
                .and_then(|v| v.as_str()),
        );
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
        let body = host::http_get(data)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut links = Vec::new();
        if let Some(arr) = val.get("sources").and_then(|v| v.as_array()) {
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

export_provider!(Anikage);
