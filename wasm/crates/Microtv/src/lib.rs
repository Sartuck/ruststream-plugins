use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://new.microtv.st";
const NAME: &str = "Microtv";

#[derive(Default)]
pub struct Microtv;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("post-card"))
        .into_iter()
        .filter_map(|card| {
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let title = select_first(card, "h3", None)?;
            let poster = select_first(card, "a img", Some("src"))
                .map(|p| fix_url(MAIN_URL, &p));
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "Movie".into(),
                poster_url: poster,
                ..Default::default()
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
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        let has_next = html.contains("Next") || html.contains("»");
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Latest Dramas".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: false,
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
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Unknown".into());
        let poster = select_first(&html, "img.featured-poster", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));

        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
            plot: None,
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
