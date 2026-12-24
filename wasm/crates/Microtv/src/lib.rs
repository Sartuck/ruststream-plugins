use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://microtv.cv";
const NAME: &str = "Microtv";

#[derive(Default)]
pub struct Microtv;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("post-card"))
        .into_iter()
        .filter_map(|card| {
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let title = select_first(card, "h3", None)?;
            let poster = select_first(card, "a img", Some("src"))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = detect_tv_type(&title, &href, default_type);
            let year = extract_year(&title);
            let quality = extract_quality(&title);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                quality,
                year,
            })
        })
        .collect()
}

impl Provider for Microtv {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest Dramas".into(),
                    data: "".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "TV Shows".into(),
                    data: "tv-shows".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Indian Dramas".into(),
                    data: "indian-dramas".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Pakistani Dramas".into(),
                    data: "pakistani-dramas".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = req.data.trim_matches('/');
        let base = if path.is_empty() {
            MAIN_URL.to_string()
        } else {
            format!("{MAIN_URL}/{path}")
        };
        let url = if page <= 1 {
            base
        } else {
            format!("{base}?page={page}")
        };
        let default_type = if path.contains("movie") {
            "Movie"
        } else {
            "TvSeries"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = html.contains("Next") || html.contains("»");
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Latest Dramas".into()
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
        let url = if page <= 1 {
            format!("{MAIN_URL}/?search={q}")
        } else {
            format!("{MAIN_URL}/?search={q}&page={page}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "TvSeries"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Unknown".into());
        let poster = select_first(&html, "img.featured-poster", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let year = extract_year(&title);
        let tv_type = detect_tv_type(&title, url, "TvSeries");

        let mut episodes = Vec::new();
        for (idx, ep_block) in extract_blocks(&html, "a", Some("episode"))
            .into_iter()
            .chain(extract_blocks(&html, "a", Some("ep-")))
            .enumerate()
        {
            if let Some(href) = select_first(ep_block, "a", Some("href")) {
                let full = fix_url(MAIN_URL, &href);
                if full.is_empty() || full == url {
                    continue;
                }
                let label = select_first(ep_block, "a", None).unwrap_or_default();
                let (s, e) = parse_season_episode(&format!("{label} {full}"));
                episodes.push(Episode {
                    data: full,
                    name: if label.is_empty() {
                        Some(format!("S{:02}E{:02}", s.unwrap_or(1), e.unwrap_or((idx + 1) as u32)))
                    } else {
                        Some(label)
                    },
                    season: Some(s.unwrap_or(1)),
                    episode: Some(e.unwrap_or((idx + 1) as u32)),
                    ..Default::default()
                });
            }
        }
        if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        } else {
            sort_and_dedup_episodes(&mut episodes);
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type,
            plot: None,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        if let Some(iframe_src) = select_first(&html, "div.embed-player iframe", Some("src")) {
            let url = fix_url(MAIN_URL, &iframe_src);
            if !url.is_empty() {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Embed Player".into(),
                    url: url.clone(),
                    referer: data.into(),
                    quality: 1080,
                    is_m3u8: url.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        if let Some(dl_href) = select_first(&html, "a.download-btn", Some("href")) {
            let url = fix_url(MAIN_URL, &dl_href);
            if !url.is_empty() {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Download".into(),
                    url: url.clone(),
                    referer: data.into(),
                    quality: 1080,
                    is_m3u8: url.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Microtv);
