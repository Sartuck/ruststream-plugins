use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://www.toontales.net";
const NAME: &str = "ToonTales";

#[derive(Default)]
pub struct ToonTales;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("item"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "a > img", Some("alt"))?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "a > img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "Cartoon".into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for ToonTales {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Cartoon".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Popeye the Sailor".into(),
                    data: "series/popeye-the-sailor".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Tom and Jerry".into(),
                    data: "series/tom-and-jerry".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Looney Tunes".into(),
                    data: "series/looney-tunes".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Merrie Melodies".into(),
                    data: "series/merrie-melodies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Classic Cartoons".into(),
                    data: "series".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "series/popeye-the-sailor"
        } else {
            req.data.trim_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{path}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Popeye the Sailor".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = format!("{MAIN_URL}/?s={q}");
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = og_meta(&html, "og:title").unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));

        let mut episodes = Vec::new();
        for (idx, ep_block) in extract_blocks(&html, "article", None)
            .into_iter()
            .chain(extract_blocks(&html, "li", Some("episode")))
            .enumerate()
        {
            if let Some(href) = select_first(ep_block, "a", Some("href")) {
                let full = fix_url(MAIN_URL, &href);
                if full.is_empty() || full == url {
                    continue;
                }
                let ep_title = select_first(ep_block, "h2, h3, a", None).unwrap_or_default();
                let (s, e) = parse_season_episode(&format!("{ep_title} {full}"));
                episodes.push(Episode {
                    data: full,
                    name: if ep_title.is_empty() {
                        Some(format!("S{:02}E{:02}", s.unwrap_or(1), e.unwrap_or((idx + 1) as u32)))
                    } else {
                        Some(ep_title)
                    },
                    season: Some(s.unwrap_or(1)),
                    episode: Some(e.unwrap_or((idx + 1) as u32)),
                });
            }
        }
        if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
            });
        } else {
            sort_and_dedup_episodes(&mut episodes);
        }

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Cartoon".into(),
            plot,
            poster_url: poster,
            year,
            episodes,
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let file = between(&html, "file: \"", "\"")
            .or_else(|| between(&html, "file:\"", "\""))
            .or_else(|| between(&html, "file: '", "'"))
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let Some(video_url) = file else {
            return Ok(vec![]);
        };
        let is_m3u8 = video_url.contains(".m3u8");
        Ok(label_links(vec![ExtractorLink {
            source: NAME.into(),
            name: NAME.into(),
            url: video_url.into(),
            referer: String::new(),
            quality: 720,
            is_m3u8,
            ..Default::default()
        }]))
    }
}

export_provider!(ToonTales);
