use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://www.toontales.net";
const NAME: &str = "ToonTales";

#[derive(Default)]
pub struct ToonTales;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", Some("class=\"c\""))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "b", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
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

    // shortcut: matches series and character names only, the site's own title search needs a browser.
    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        if page > 1 {
            return Ok(vec![]);
        }
        let html = host::http_get(&format!("{MAIN_URL}/"))?;
        let query = query.trim().to_lowercase();
        let mut out: Vec<SearchResponse> = Vec::new();
        for link in extract_blocks(&html, "a", Some("href=")) {
            let Some(href) = select_first(link, "a", Some("href")) else { continue };
            if !href.starts_with("/series/") && !href.starts_with("/characters/") {
                continue;
            }
            let title = select_first(link, "a", None).unwrap_or_default();
            let title = title.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace());
            let url = fix_url(MAIN_URL, &href);
            if title.to_lowercase().contains(&query) && !out.iter().any(|r| r.url == url) {
                out.push(SearchResponse {
                    name: title.into(),
                    url,
                    api_name: NAME.into(),
                    tv_type: "Cartoon".into(),
                    ..Default::default()
                });
            }
        }
        out.extend(parse_cards(&html).into_iter().filter(|c| c.name.to_lowercase().contains(&query)));
        Ok(out)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = og_meta(&html, "og:title").unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));

        let mut episodes = Vec::new();
        if !url.contains("/short/") {
            let mut cards = parse_cards(&html);
            // shortcut: first 8 pages of a series, enough for all but the biggest ones.
            for page in 2..=8 {
                if !html.contains("/page/2/") {
                    break;
                }
                let Ok(next) = host::http_get(&format!("{}/page/{page}/", url.trim_end_matches('/'))) else { break };
                let more = parse_cards(&next);
                if more.is_empty() {
                    break;
                }
                cards.extend(more);
            }
            for (idx, card) in cards.into_iter().enumerate() {
                episodes.push(Episode {
                    data: card.url,
                    name: Some(card.name),
                    season: Some(1),
                    episode: Some((idx + 1) as u32),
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
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Cartoon".into(),
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let Some(video_url) = og_meta(&html, "og:video") else {
            return Ok(vec![]);
        };
        let is_m3u8 = video_url.contains(".m3u8");
        Ok(label_links(vec![ExtractorLink {
            source: NAME.into(),
            name: NAME.into(),
            url: video_url,
            referer: String::new(),
            quality: 720,
            is_m3u8,
            ..Default::default()
        }]))
    }
}

export_provider!(ToonTales);
