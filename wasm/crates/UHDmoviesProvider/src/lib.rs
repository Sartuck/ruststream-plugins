use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://uhdmovies.my";
const NAME: &str = "UHDmovies";

#[derive(Default)]
pub struct UHDmoviesProvider;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", Some("gridlove-post"))
        .into_iter()
        .filter_map(|card| {
            let href = select_first(card, "div.entry-image > a", Some("href"))
                .or_else(|| select_first(card, "a", Some("href")))?;
            let title = select_first(card, "h1.entry-title", None)
                .or_else(|| select_first(card, "div.entry-image > a", Some("title")))
                .or_else(|| select_first(card, "div.entry-image > a > img", Some("alt")))?;
            let poster = select_first(card, "div.entry-image > a > img", Some("data-src"))
                .or_else(|| select_first(card, "div.entry-image > a > img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            Some(SearchResponse {
                name: title,
                url: fix_url(MAIN_URL, &href),
                api_name: NAME.into(),
                tv_type: "Movie".into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

fn is_direct_media(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains(".mkv") || lower.contains(".mp4") || lower.contains(".m3u8")
}

impl Provider for UHDmoviesProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "movies/"
        } else {
            req.data.trim_start_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{path}")
        } else {
            format!("{MAIN_URL}/{path}page/{page}/")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Movies".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/?s={q}")
        } else {
            format!("{MAIN_URL}/page/{page}/?s={q}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.gridlove-content div.entry-header h1.entry-title", None)
            .or_else(|| select_first(&html, "h1.entry-title", None))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "div.entry-content > p img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));

        let mut episodes = Vec::new();
        let mut seen = Vec::new();
        for href in select_all(&html, "div.entry-content a", Some("href")) {
            let full = fix_url(MAIN_URL, &href);
            if full.is_empty() || seen.contains(&full) {
                continue;
            }
            let lower = full.to_ascii_lowercase();
            if lower.contains("driveleech")
                || lower.contains("driveseed")
                || lower.contains("hubcloud")
                || lower.contains("tech.unblockedgames")
                || is_direct_media(&lower)
            {
                seen.push(full.clone());
                let idx = episodes.len() + 1;
                episodes.push(Episode {
                    data: full,
                    name: Some(format!("Link {idx}")),
                    season: Some(1),
                    episode: Some(idx as u32),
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

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
            poster_url: poster,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        if is_direct_media(data) {
            return Ok(vec![ExtractorLink {
                source: NAME.into(),
                name: NAME.into(),
                url: data.into(),
                referer: format!("{MAIN_URL}/"),
                quality: 1080,
                is_m3u8: data.to_ascii_lowercase().contains(".m3u8"),
                ..Default::default()
            }]);
        }

        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for href in select_all(&html, "a[href]", Some("href")) {
            let full = fix_url(data, &href);
            if is_direct_media(&full)
                || full.contains("workers.dev")
                || full.contains("pixeldrain")
                || full.contains("hubcdn")
            {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Direct".into(),
                    url: full.clone(),
                    referer: data.into(),
                    quality: 1080,
                    is_m3u8: full.to_ascii_lowercase().contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(UHDmoviesProvider);
