use ruststream_sdk::*;
use serde_json::{json, Value};

const MAIN_URL: &str =
    "https://raw.githubusercontent.com/Jitendra-unatti/fancode/refs/heads/main/data/fancode.json";
const DEFAULT_POSTER: &str =
    "https://www.fancode.com/skillup-uploads/fc-web/home-page-new-arc/hero-image/v1/hero-image-dweb-v4.png";
const NAME: &str = "PublicSportsIPTV";

#[derive(Default)]
pub struct PublicSportsIPTV;

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn match_to_search(m: &Value) -> Option<SearchResponse> {
    let title = str_field(m, "title")?;
    let tournament = str_field(m, "tournament").unwrap_or_default();
    let poster = m
        .get("image_cdn")
        .and_then(|c| str_field(c, "CLOUDFARE"))
        .or_else(|| str_field(m, "image"))
        .unwrap_or_else(|| DEFAULT_POSTER.to_string());

    let cdn = m.get("STREAMING_CDN").unwrap_or(&Value::Null);
    let payload = json!({
        "title": title,
        "tournament": tournament,
        "poster": poster,
        "primary": str_field(cdn, "Primary_Playback_URL"),
        "fancode": str_field(cdn, "fancode_cdn"),
        "dai": str_field(cdn, "dai_google_cdn"),
        "cloudfront": str_field(cdn, "cloudfront_cdn"),
        "sony": str_field(cdn, "sony_cdn"),
    });

    Some(SearchResponse {
        name: title,
        url: payload.to_string(),
        api_name: NAME.into(),
        tv_type: "Live".into(),
        poster_url: Some(poster),
        ..Default::default()
    })
}

fn fetch_matches() -> Result<Vec<Value>, String> {
    let body = host::http_get(MAIN_URL)?;
    let val: Value = serde_json::from_str(&body).map_err(|e| format!("json error: {e}"))?;
    Ok(val
        .get("matches")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default())
}

impl Provider for PublicSportsIPTV {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Live".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Live Matches".into(),
                    data: "live".into(),
                    horizontal_images: true,
                },
                MainPageRequest {
                    name: "Upcoming & Other Matches".into(),
                    data: "upcoming".into(),
                    horizontal_images: true,
                },
            ],
        }
    }

    fn get_main_page(&self, _page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let matches = fetch_matches()?;
        let mut live = Vec::new();
        let mut upcoming = Vec::new();
        for m in &matches {
            let Some(item) = match_to_search(m) else {
                continue;
            };
            let is_live = str_field(m, "status")
                .map(|s| s.to_ascii_uppercase().contains("LIVE"))
                .unwrap_or(false);
            if is_live {
                live.push(item);
            } else {
                upcoming.push(item);
            }
        }
        let items = match req.data.as_str() {
            "live" => vec![HomePageList {
                name: if req.name.is_empty() { "Live Matches".into() } else { req.name },
                list: live,
                is_horizontal_images: req.horizontal_images,
            }],
            "upcoming" => vec![HomePageList {
                name: if req.name.is_empty() { "Upcoming & Other Matches".into() } else { req.name },
                list: upcoming,
                is_horizontal_images: req.horizontal_images,
            }],
            _ => {
                let mut all = Vec::new();
                if !live.is_empty() {
                    all.push(HomePageList {
                        name: if req.name.is_empty() { "Live Matches".into() } else { req.name.clone() },
                        list: live,
                        is_horizontal_images: true,
                    });
                }
                if !upcoming.is_empty() {
                    all.push(HomePageList {
                        name: "Upcoming & Other Matches".into(),
                        list: upcoming,
                        is_horizontal_images: true,
                    });
                }
                all
            }
        };
        Ok(HomePageResponse {
            items,
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = query.trim().to_ascii_lowercase();
        let matches = fetch_matches()?;
        Ok(matches
            .iter()
            .filter(|m| {
                if q.is_empty() {
                    return true;
                }
                let t = str_field(m, "title").unwrap_or_default().to_ascii_lowercase();
                let tour = str_field(m, "tournament").unwrap_or_default().to_ascii_lowercase();
                t.contains(&q) || tour.contains(&q)
            })
            .filter_map(match_to_search)
            .collect())
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let parsed: Value = serde_json::from_str(url).unwrap_or(Value::Null);
        let title = str_field(&parsed, "title").unwrap_or_else(|| NAME.into());
        let poster = str_field(&parsed, "poster").unwrap_or_else(|| DEFAULT_POSTER.into());
        let plot = str_field(&parsed, "tournament").unwrap_or_else(|| {
            "FanCode live sports streaming.".into()
        });

        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Live".into(),
            plot: Some(plot),
            poster_url: Some(poster),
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
        let parsed: Value = serde_json::from_str(data).unwrap_or(Value::Null);
        let mut links = Vec::new();
        let cdns = [
            ("primary", "Primary"),
            ("fancode", "FanCode CDN"),
            ("dai", "DAI Google CDN"),
            ("cloudfront", "CloudFront CDN"),
            ("sony", "Sony CDN"),
        ];
        for (key, label) in cdns {
            if let Some(u) = str_field(&parsed, key) {
                let is_m3u8 = u.contains(".m3u8");
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: label.into(),
                    url: u,
                    referer: "https://www.fancode.com/".into(),
                    quality: 1080,
                    is_m3u8,
                    ..Default::default()
                });
            }
        }
        Ok(links)
    }
}

export_provider!(PublicSportsIPTV);
