use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://vegamovies.latino";
const NAME: &str = "VegaMovies";

#[derive(Default)]
pub struct VegaMovies;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    let mut cards = extract_blocks(html, "article", None);
    if cards.is_empty() {
        let grid = between(html, "movies-grid", "</div>").unwrap_or(html);
        cards = extract_blocks(grid, "a", None);
    }
    cards
        .into_iter()
        .filter_map(|card| {
            let href = select_first(card, "a", Some("href"))?;
            let title = select_first(card, "a", Some("title"))
                .or_else(|| select_first(card, "h3, h2", None))
                .or_else(|| select_first(card, "img", Some("alt")))?;
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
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

impl Provider for VegaMovies {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            format!("/page/{page}/")
        } else {
            req.data.replace("%d", &page.to_string())
        };
        let url = fix_url(MAIN_URL, &path);
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Home".into()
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
        let title = select_first(&html, "h1.entry-title, h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "p > img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));

        let mut episodes = Vec::new();
        let mut seen = Vec::new();
        for href in select_all(&html, "p > a[href]", Some("href")) {
            let full = fix_url(MAIN_URL, &href);
            if full.is_empty() || seen.contains(&full) {
                continue;
            }
            let lower = full.to_ascii_lowercase();
            if lower.contains("vcloud")
                || lower.contains("gdirect")
                || lower.contains("hubcloud")
                || lower.contains("fastdl")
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
        if let Some(m) = og_meta(&html, "og:video:url")
            .or_else(|| select_first(&html, "video source", Some("src")))
            .or_else(|| between(&html, "file:\"", "\"").map(str::to_string))
        {
            let fixed = fix_url(data, &m);
            links.push(ExtractorLink {
                source: NAME.into(),
                name: NAME.into(),
                url: fixed.clone(),
                referer: data.into(),
                quality: 1080,
                is_m3u8: fixed.to_ascii_lowercase().contains(".m3u8"),
                ..Default::default()
            });
        }
        for href in select_all(&html, "a[href]", Some("href")) {
            let full = fix_url(data, &href);
            if is_direct_media(&full) || full.contains("workers.dev") || full.contains("pixeldrain") {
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

export_provider!(VegaMovies);
