use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://fibwatch.art";
const NAME: &str = "FibWatch";

#[derive(Default)]
pub struct Fibwatch;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("video-thumb"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "p.hptag", None)
                .or_else(|| select_first(card, "div.video-thumb img", Some("alt")))
                .or_else(|| select_first(card, "img", Some("alt")))?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src"))
                .or_else(|| select_first(card, "img", Some("data-src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = detect_tv_type(&title, &href, default_type);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

fn extract_video_url(html: &str) -> Option<String> {
    if let Some(u) = between(html, "VIDEO_URL = \"", "\"")
        .or_else(|| between(html, "VIDEO_URL = '", "'"))
        .or_else(|| between(html, "VIDEO_URL=\"", "\""))
        .or_else(|| between(html, "VIDEO_URL='", "'"))
    {
        if !u.is_empty() {
            return Some(u.to_string());
        }
    }
    select_first(html, "video source", Some("src"))
        .or_else(|| select_first(html, "source", Some("src")))
}

impl Provider for Fibwatch {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "bn".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Trending Videos".into(), data: "videos/trending".into(), horizontal_images: true },
                MainPageRequest { name: "Latest Videos".into(), data: "videos/latest".into(), horizontal_images: true },
                MainPageRequest { name: "Top Videos".into(), data: "videos/top".into(), horizontal_images: true },
                MainPageRequest { name: "Movies".into(), data: "videos/category/1".into(), horizontal_images: true },
                MainPageRequest { name: "Web Series".into(), data: "videos/category/2".into(), horizontal_images: true },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "videos/trending"
        } else {
            req.data.trim_start_matches('/')
        };
        let url = format!("{MAIN_URL}/{path}?page_id={page}");
        let default_type = if req.name.to_ascii_lowercase().contains("series") || path.ends_with("/2") {
            "TvSeries"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Trending Videos".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = format!("{MAIN_URL}/search?keyword={q}&page_id={page}");
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = og_meta(&html, "og:title")
            .or_else(|| select_first(&html, "h1", None))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");

        let mut episodes = Vec::new();
        for (idx, href) in select_all(
            &html,
            "div#episodesList a, div.episodes-grid a, div#episodes-popup a.res-btn",
            Some("href"),
        )
        .into_iter()
        .enumerate()
        {
            let ep_url = fix_url(MAIN_URL, &href);
            if ep_url.is_empty() {
                continue;
            }
            let (s, e) = parse_season_episode(&ep_url);
            let s_num = s.unwrap_or(1);
            let e_num = e.unwrap_or((idx + 1) as u32);
            episodes.push(Episode {
                data: ep_url,
                name: Some(format!("S{s_num:02}E{e_num:02}")),
                season: Some(s_num),
                episode: Some(e_num),
                ..Default::default()
            });
        }

        if episodes.is_empty() {
            if let Some(vid_id) = select_first(&html, "input#video-id", Some("value")) {
                if let Ok(ep_html) =
                    host::http_get(&format!("{MAIN_URL}/ajax/episodes.php?video_id={vid_id}"))
                {
                    for (idx, href) in select_all(&ep_html, "a", Some("href"))
                        .into_iter()
                        .enumerate()
                    {
                        let ep_url = fix_url(MAIN_URL, &href);
                        if !ep_url.is_empty() {
                            let (s, e) = parse_season_episode(&ep_url);
                            let s_num = s.unwrap_or(1);
                            let e_num = e.unwrap_or((idx + 1) as u32);
                            episodes.push(Episode {
                                data: ep_url,
                                name: Some(format!("S{s_num:02}E{e_num:02}")),
                                season: Some(s_num),
                                episode: Some(e_num),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }
        sort_and_dedup_episodes(&mut episodes);

        let tv_type = if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
            "Movie"
        } else {
            "TvSeries"
        };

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
        let mut links = Vec::new();
        let page_url = if let Ok(val) = serde_json::from_str::<Value>(data) {
            if let Some(arr) = val.get("current").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(u) = item.get("url").and_then(|v| v.as_str()) {
                        let target = fix_url(MAIN_URL, u);
                        if let Ok(html) = host::http_get(&target) {
                            if let Some(vurl) = extract_video_url(&html) {
                                links.push(ExtractorLink {
                                    source: NAME.into(),
                                    name: item
                                        .get("quality")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or(NAME)
                                        .into(),
                                    url: vurl.clone(),
                                    referer: format!("{MAIN_URL}/"),
                                    quality: 720,
                                    is_m3u8: vurl.contains(".m3u8"),
                                    ..Default::default()
                                });
                            }
                        }
                    }
                }
                return Ok(label_links(links));
            }
            data.to_string()
        } else {
            data.to_string()
        };

        let html = host::http_get(&page_url)?;
        if let Some(vurl) = extract_video_url(&html) {
            links.push(ExtractorLink {
                source: NAME.into(),
                name: NAME.into(),
                url: vurl.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8: vurl.contains(".m3u8"),
                ..Default::default()
            });
        }
        if let Some(dl_href) = select_first(
            &html,
            "a.hidden-button.buttonDownloadnew, a#fwDownloadBtn, a[href*=url=]",
            Some("href"),
        ) {
            let dl_url = dl_href
                .split("url=")
                .nth(1)
                .unwrap_or(&dl_href)
                .trim()
                .to_string();
            if dl_url.starts_with("http") {
                if let Ok(dl_html) = host::http_get(&dl_url) {
                    if let Some(vurl) = extract_video_url(&dl_html) {
                        links.push(ExtractorLink {
                            source: NAME.into(),
                            name: "Download".into(),
                            url: vurl.clone(),
                            referer: format!("{MAIN_URL}/"),
                            quality: 720,
                            is_m3u8: vurl.contains(".m3u8"),
                            ..Default::default()
                        });
                    }
                }
            }
        }
        Ok(label_links(links))
    }
}

export_provider!(Fibwatch);
