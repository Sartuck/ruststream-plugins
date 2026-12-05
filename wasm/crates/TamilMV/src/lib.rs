use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://www.1tamilmv.rsvp";
const NAME: &str = "TamilMV";

#[derive(Default)]
pub struct TamilMV;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "li", Some("ipsDataItem"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h4 a, a", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "h4 a, a", Some("href"))?);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "Movie".into(),
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for TamilMV {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "ta".into(),
            supported_types: vec!["Movie".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let url = if page <= 1 {
            format!("{MAIN_URL}/")
        } else {
            format!("{MAIN_URL}/index.php?/page/{page}/")
        };
        let html = host::http_get(&url)?;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest".into() } else { req.name },
                list: parse_cards(&html),
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/index.php?/search/&q={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None).unwrap_or_else(|| "Movie".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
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
        for href in select_all(&html, "a[href^=\"magnet:\"]", Some("href")) {
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Magnet".into(),
                url: href,
                referer: String::new(),
                quality: 1080,
                is_m3u8: false,
                ..Default::default()
            });
        }
        Ok(links)
    }
}

export_provider!(TamilMV);
