use phisher_common::*;
use ruststream_sdk::*;
use serde::{Deserialize, Serialize};

const MAIN_URL: &str = "https://masstamilan.dev";
const NAME: &str = "MassTamilan";

#[derive(Default)]
pub struct MassTamilanProvider;

#[derive(Serialize, Deserialize)]
struct TrackLink {
    name: String,
    url: String,
}

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("a-i"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "div h2", None)?;
            let raw_href = select_first(card, "a", Some("href"))?;
            let href = fix_url(MAIN_URL, &raw_href);
            let poster = select_first(card, "a picture img", Some("src"))
                .map(|p| fix_url(MAIN_URL, &p));
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "Music".into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for MassTamilanProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "ta".into(),
            supported_types: vec!["Music".into(), "Movie".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest Updates".into(),
                    data: "latest-updates".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Tamil Songs".into(),
                    data: "tamil-songs".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Telugu Songs".into(),
                    data: "telugu-songs".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hindi Songs".into(),
                    data: "hindi-songs".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Malayalam Songs".into(),
                    data: "malayalam-songs".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "latest-updates" } else { req.data.trim_matches('/') };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{path}")
        } else {
            format!("{MAIN_URL}/{path}?page={page}")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest Updates".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search?keyword={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None).unwrap_or_else(|| "Album".into());
        let poster = select_first(&html, "figure.ib > picture > img", Some("src"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "#movie-handle", None);
        let year = select_first(&html, "a[href*=year]", None)
            .and_then(|y| y.trim().parse::<i32>().ok());

        let mut episodes = Vec::new();
        for (idx, tr) in extract_blocks(&html, "tr", Some("itemprop")).into_iter().enumerate() {
            let ep_name = select_first(tr, "td > span > h2 > span[itemprop~=name] > a", None)
                .or_else(|| select_first(tr, "a", None));
            let mut links = Vec::new();
            for a in extract_blocks(tr, "a", Some("href=")) {
                if let (Some(txt), Some(href)) = (select_first(a, ".", None), select_first(a, ".", Some("href"))) {
                    if href.contains("/downloader/") || href.ends_with(".mp3") || txt.contains("kbps") {
                        links.push(TrackLink {
                            name: txt,
                            url: fix_url(MAIN_URL, &href),
                        });
                    }
                }
            }
            if !links.is_empty() {
                if let Ok(data) = serde_json::to_string(&links) {
                    episodes.push(Episode {
                        data,
                        name: ep_name,
                        season: Some(1),
                        episode: Some((idx + 1) as u32),
                        ..Default::default()
                    });
                }
            }
        }

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Music".into(),
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let tracks: Vec<TrackLink> = serde_json::from_str(data).map_err(|e| e.to_string())?;
        Ok(tracks
            .into_iter()
            .map(|t| ExtractorLink {
                source: t.name.clone(),
                name: t.name,
                url: t.url,
                referer: format!("{MAIN_URL}/"),
                quality: 320,
                is_m3u8: false,
                ..Default::default()
            })
            .collect())
    }
}

export_provider!(MassTamilanProvider);
