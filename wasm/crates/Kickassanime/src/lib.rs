use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;
use std::collections::HashMap;

const MAIN_URL: &str = "https://kaa.lt";
const NAME: &str = "KickassAnime";

#[derive(Default)]
pub struct Kickassanime;

fn proper_anime_link(uri: &str) -> String {
    let trimmed = if uri.contains("/episode") {
        uri.rsplit_once('/').map(|(a, _)| a).unwrap_or(uri)
    } else {
        uri
    };
    fix_url(MAIN_URL, trimmed)
}

fn image_url(hq: Option<&str>) -> Option<String> {
    let link = hq?.trim();
    if link.is_empty() {
        return None;
    }
    if link.starts_with(MAIN_URL) || link.starts_with("http") {
        Some(link.to_string())
    } else {
        Some(format!("{MAIN_URL}/image/poster/{link}.webp"))
    }
}

fn parse_results(arr: &[Value]) -> Vec<SearchResponse> {
    arr.iter()
        .filter_map(|item| {
            let slug = item.get("slug").and_then(|v| v.as_str())?;
            let title = item
                .get("title_en")
                .or_else(|| item.get("title"))
                .and_then(|v| v.as_str())?
                .replace('"', "");
            let hq = item
                .get("poster")
                .and_then(|p| p.get("hq").or_else(|| p.get("sm")))
                .and_then(|v| v.as_str());
            let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let tv_type = match kind.to_ascii_lowercase().as_str() {
                "movie" => "AnimeMovie",
                "ova" | "ona" | "special" => "OVA",
                _ => "Anime",
            };
            Some(SearchResponse {
                name: title,
                url: proper_anime_link(slug),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: image_url(hq),
                ..Default::default()
            })
        })
        .collect()
}

fn fix_player_url(raw: &str) -> String {
    let t = raw.trim();
    if t.starts_with("//") {
        format!("https:{t}")
    } else {
        t.to_string()
    }
}

fn kaa_player_url(src: &str) -> String {
    if src.contains("/player?") {
        return src.to_string();
    }
    let id = src
        .split("id=")
        .nth(1)
        .and_then(|s| s.split('&').next())
        .unwrap_or("");
    if id.is_empty() {
        return src.to_string();
    }
    let source = src
        .split("source=")
        .nth(1)
        .and_then(|s| s.split('&').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("vidstream");
    let base = src
        .split('/')
        .take(3)
        .collect::<Vec<_>>()
        .join("/");
    format!("{base}/cat-player/player?id={id}&source={source}&type=hls")
}

impl Provider for Kickassanime {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Recent".into(),
                    data: "api/show/recent".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "api/anime?sort=popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "api/anime?type=movie".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "OVA".into(),
                    data: "api/anime?type=ova".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let url = if req.data.is_empty() {
            format!("{MAIN_URL}/api/show/recent?page={page}")
        } else if req.data.starts_with("filter") {
            format!("{MAIN_URL}/api/anime?page={page}&{}", req.data)
        } else {
            let base = if req.data.starts_with("http") {
                req.data.clone()
            } else {
                format!("{MAIN_URL}/{}", req.data.trim_start_matches('/'))
            };
            let sep = if base.contains('?') { '&' } else { '?' };
            format!("{base}{sep}page={page}")
        };
        let body = host::http_get(&url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let list = val
            .get("result")
            .and_then(|v| v.as_array())
            .map(|a| parse_results(a))
            .unwrap_or_default();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Home".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let mut headers = HashMap::new();
        headers.insert("Accept".into(), "*/*".into());
        headers.insert("Content-Type".into(), "application/json".into());
        headers.insert("x-origin".into(), "kickass-anime.ru".into());
        let payload = serde_json::json!({
            "page": page.to_string(),
            "query": query,
        })
        .to_string();
        let body = host::http_request(
            "POST",
            &format!("{MAIN_URL}/api/fsearch"),
            Some(headers),
            Some(&payload),
        )?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let arr = val
            .get("result")
            .and_then(|v| v.as_array())
            .or_else(|| val.as_array())
            .map(|a| parse_results(a))
            .unwrap_or_default();
        Ok(arr)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let slug = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let show_json = host::http_get(&format!("{MAIN_URL}/api/show/{slug}"))?;
        let show: Value = serde_json::from_str(&show_json).unwrap_or(Value::Null);
        let title = show
            .get("title_en")
            .or_else(|| show.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("Anime")
            .to_string();
        let plot = show.get("synopsis").and_then(|v| v.as_str()).map(str::to_string);
        let poster = image_url(
            show.get("poster")
                .and_then(|p| p.get("hq").or_else(|| p.get("sm")))
                .and_then(|v| v.as_str()),
        );
        let lang_code = show
            .get("locales")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .unwrap_or("ja-JP");

        let eps_json = host::http_get(&format!(
            "{MAIN_URL}/api/show/{slug}/episodes?ep=1&lang={lang_code}"
        ))?;
        let eps_val: Value = serde_json::from_str(&eps_json).unwrap_or(Value::Null);
        let mut episodes = Vec::new();
        if let Some(arr) = eps_val.get("result").and_then(|v| v.as_array()) {
            for (idx, ep) in arr.iter().enumerate() {
                let ep_slug = ep.get("slug").and_then(|v| v.as_str()).unwrap_or("");
                let ep_num = ep
                    .get("episode_number")
                    .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64)))
                    .unwrap_or((idx + 1) as u64) as u32;
                let ep_name = ep
                    .get("title")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                episodes.push(Episode {
                    data: format!("{MAIN_URL}/api/show/{slug}/episode/{ep_slug}?lang={lang_code}"),
                    name: ep_name,
                    season: Some(1),
                    episode: Some(ep_num),
                    ..Default::default()
                });
            }
        }

        let kind = show.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let tv_type = match kind.to_ascii_lowercase().as_str() {
            "movie" => "AnimeMovie",
            "ova" | "ona" | "special" => "OVA",
            _ => "Anime",
        };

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
        let ep_url = data.split("?lang=").next().unwrap_or(data);
        let body = host::http_get(ep_url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let mut links = Vec::new();
        if let Some(servers) = val.get("servers").and_then(|v| v.as_array()) {
            for srv in servers {
                let srv_name = srv.get("name").and_then(|v| v.as_str()).unwrap_or(NAME);
                let Some(raw_src) = srv.get("src").and_then(|v| v.as_str()) else { continue };
                let player_url = kaa_player_url(&fix_player_url(raw_src));
                let Ok(player_html) = host::http_get(&player_url) else { continue };
                let referer = player_url.split('/').take(3).collect::<Vec<_>>().join("/") + "/";
                if let Some(m3u8) = between(&player_html, "\"hls\":\"", "\"")
                    .or_else(|| between(&player_html, "file:\"", "\""))
                    .or_else(|| between(&player_html, "source src=\"", "\""))
                {
                    let clean = m3u8.replace("\\/", "/");
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: srv_name.into(),
                        url: fix_player_url(&clean),
                        referer,
                        quality: 1080,
                        is_m3u8: clean.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
        Ok(label_links(links))
    }
}

export_provider!(Kickassanime);
