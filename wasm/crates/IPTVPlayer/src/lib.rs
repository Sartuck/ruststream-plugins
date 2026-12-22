use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://raw.githubusercontent.com/phisher98/Utils/main/15APR2024.m3u";
const NAME: &str = "IPTV Player";

#[derive(Default)]
pub struct IPTVPlayer;

struct Channel {
    title: String,
    url: String,
    poster: Option<String>,
}

fn parse_m3u(m3u: &str) -> Vec<Channel> {
    let mut channels = Vec::new();
    let lines: Vec<&str> = m3u.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].starts_with("#EXTINF:") {
            let ext = lines[i];
            let title = ext
                .rsplit(',')
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Channel")
                .to_string();
            let poster = between(ext, "tvg-logo=\"", "\"")
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let mut j = i + 1;
            while j < lines.len() && lines[j].starts_with('#') {
                j += 1;
            }
            if j < lines.len() && lines[j].starts_with("http") {
                channels.push(Channel {
                    title,
                    url: lines[j].to_string(),
                    poster,
                });
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    channels
}

fn channel_to_search(ch: &Channel) -> SearchResponse {
    let payload = serde_json::json!({
        "title": ch.title,
        "url": ch.url,
        "poster": ch.poster,
    })
    .to_string();
    SearchResponse {
        name: ch.title.clone(),
        url: payload,
        api_name: NAME.into(),
        tv_type: "Live".into(),
        poster_url: ch.poster.clone(),
        ..Default::default()
    }
}

impl Provider for IPTVPlayer {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Live".into()],
            has_main_page: true,
            main_pages: vec![MainPageRequest {
                name: "Live TV".into(),
                data: "".into(),
                horizontal_images: false,
            }],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        if page > 1 {
            return Ok(HomePageResponse {
                items: vec![],
                has_next: false,
            });
        }
        let m3u_url = if req.data.starts_with("http") {
            req.data.as_str()
        } else {
            MAIN_URL
        };
        let m3u = host::http_get(m3u_url)?;
        let list: Vec<SearchResponse> = parse_m3u(&m3u).iter().map(channel_to_search).collect();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Live TV".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let m3u = host::http_get(MAIN_URL)?;
        let q = query.to_ascii_lowercase();
        Ok(parse_m3u(&m3u)
            .iter()
            .filter(|ch| ch.title.to_ascii_lowercase().contains(&q))
            .map(channel_to_search)
            .collect())
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let (title, stream_url, poster) = if let Ok(val) = serde_json::from_str::<Value>(url) {
            (
                val.get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Channel")
                    .to_string(),
                val.get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or(url)
                    .to_string(),
                val.get("poster")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
            )
        } else {
            ("Channel".into(), url.into(), None)
        };

        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Live".into(),
            poster_url: poster,
            episodes: vec![Episode {
                data: stream_url,
                name: Some(title),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let (title, stream_url) = if let Ok(val) = serde_json::from_str::<Value>(data) {
            (
                val.get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or(NAME)
                    .to_string(),
                val.get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or(data)
                    .to_string(),
            )
        } else {
            (NAME.into(), data.into())
        };
        Ok(vec![ExtractorLink {
            source: NAME.into(),
            name: title,
            url: stream_url.clone(),
            referer: String::new(),
            quality: 720,
            is_m3u8: stream_url.contains(".m3u8"),
            ..Default::default()
        }])
    }
}

export_provider!(IPTVPlayer);
