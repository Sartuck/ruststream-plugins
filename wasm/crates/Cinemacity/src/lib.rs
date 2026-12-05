use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://cinemacity.cc";
const NAME: &str = "Cinemacity";

#[derive(Default)]
pub struct Cinemacity;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("dar-short_item"))
        .into_iter()
        .filter_map(|card| {
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let raw_title = select_first(card, "a", None)?;
            let title = raw_title.split('(').next().unwrap_or(&raw_title).trim().to_string();
            if title.is_empty() {
                return None;
            }
            let poster = select_first(card, "div.dar-short_bg a", Some("href"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let is_series = href.to_ascii_lowercase().contains("/tv-series/");
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: if is_series { "TvSeries".into() } else { "Movie".into() },
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Cinemacity {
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
        let data = if req.data.is_empty() {
            "movies"
        } else {
            req.data.trim_start_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{data}")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Movies".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!(
            "{MAIN_URL}/index.php?do=search&subaction=search&story={}&search_start={page}",
            url_encode(query)
        );
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let is_series = url.to_ascii_lowercase().contains("/tv-series/");

        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: if is_series { "TvSeries".into() } else { "Movie".into() },
            plot,
            poster_url: poster,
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
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for src in select_all(&html, "video source, video, iframe", Some("src")) {
            let full = fix_url(MAIN_URL, &src);
            if !full.is_empty() {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: if full.contains(".m3u8") { "HLS".into() } else { "Stream".into() },
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: full.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Cinemacity);
