use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://www.febbox.com";
const CINEMETA: &str = "https://v3-cinemeta.strem.io";
const NAME: &str = "SuperStream";

#[derive(Default)]
pub struct SuperStream;

fn parse_metas(json_str: &str, default_type: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else { return vec![] };
    let Some(metas) = val.get("metas").and_then(|v| v.as_array()) else { return vec![] };
    metas.iter().filter_map(|m| {
        let name = m.get("name").and_then(|v| v.as_str())?.to_string();
        let id = m.get("id").and_then(|v| v.as_str())?;
        let kind = m.get("type").and_then(|v| v.as_str()).unwrap_or(default_type);
        let tv_type = if kind == "series" { "TvSeries" } else { "Movie" };
        let poster = m.get("poster").and_then(|v| v.as_str()).map(str::to_string);
        Some(SearchResponse {
            name,
            url: format!("{CINEMETA}/meta/{kind}/{id}.json"),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            poster_url: poster,
            ..Default::default()
        })
    }).collect()
}

impl Provider for SuperStream {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["AsianDrama".into(), "TvSeries".into(), "Anime".into(), "Movie".into(), "Cartoon".into(), "AnimeMovie".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let skip = (page.saturating_sub(1)) * 20;
        let kind = if req.data.contains("series") { "series" } else { "movie" };
        let url = format!("{CINEMETA}/catalog/{kind}/top/skip={skip}.json");
        let body = host::http_get(&url)?;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Popular".into() } else { req.name },
                list: parse_metas(&body, kind),
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let mut out = Vec::new();
        for kind in ["movie", "series"] {
            if let Ok(body) = host::http_get(&format!("{CINEMETA}/catalog/{kind}/top/search={q}.json")) {
                out.extend(parse_metas(&body, kind));
            }
        }
        Ok(out)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let body = host::http_get(url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let meta = val.get("meta").unwrap_or(&val);
        let title = meta.get("name").and_then(|v| v.as_str()).unwrap_or("Title").to_string();
        let kind = meta.get("type").and_then(|v| v.as_str()).unwrap_or("movie");
        let id = meta.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let poster = meta.get("poster").and_then(|v| v.as_str()).map(str::to_string);
        let plot = meta.get("description").and_then(|v| v.as_str()).map(str::to_string);
        let mut episodes = Vec::new();
        if let Some(videos) = meta.get("videos").and_then(|v| v.as_array()) {
            for v in videos {
                let s = v.get("season").and_then(|x| x.as_u64()).unwrap_or(1) as u32;
                let e = v.get("episode").and_then(|x| x.as_u64()).unwrap_or(1) as u32;
                let ep_id = v.get("id").and_then(|x| x.as_str()).unwrap_or(id);
                let ep_name = v.get("title").or_else(|| v.get("name")).and_then(|x| x.as_str()).map(str::to_string);
                episodes.push(Episode {
                    data: format!("{kind}|{ep_id}"),
                    name: ep_name,
                    season: Some(s),
                    episode: Some(e),
                    ..Default::default()
                });
            }
        }
        let tv_type = if episodes.is_empty() { "Movie" } else { "TvSeries" };
        if episodes.is_empty() {
            episodes.push(Episode {
                data: format!("{kind}|{id}"),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        }
        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let mut parts = data.splitn(2, '|');
        let kind = parts.next().unwrap_or("movie");
        let id = parts.next().unwrap_or(data);
        let mut links = Vec::new();
        for addon in ["https://torrentio.strem.fun", "https://mediafusion.elfhosted.com"] {
            let stream_url = format!("{addon}/stream/{kind}/{id}.json");
            let Ok(body) = host::http_get(&stream_url) else { continue };
            let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            if let Some(arr) = val.get("streams").and_then(|v| v.as_array()) {
                for s in arr {
                    if let Some(u) = s.get("url").and_then(|v| v.as_str()) {
                        let name = s.get("name").or_else(|| s.get("title")).and_then(|v| v.as_str()).unwrap_or("Stream");
                        links.push(ExtractorLink {
                            source: NAME.into(),
                            name: name.into(),
                            url: u.into(),
                            referer: format!("{MAIN_URL}/"),
                            quality: 1080,
                            is_m3u8: u.contains(".m3u8"),
                            ..Default::default()
                        });
                    } else if let Some(ih) = s.get("infoHash").and_then(|v| v.as_str()) {
                        let name = s.get("title").or_else(|| s.get("name")).and_then(|v| v.as_str()).unwrap_or("Magnet");
                        links.push(ExtractorLink {
                            source: NAME.into(),
                            name: name.into(),
                            url: format!("magnet:?xt=urn:btih:{ih}"),
                            referer: String::new(),
                            quality: 1080,
                            is_m3u8: false,
                            ..Default::default()
                        });
                    }
                }
            }
        }
        Ok(links)
    }
}

export_provider!(SuperStream);
