use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://pinoymoviepedia.ru";
const NAME: &str = "Pinoymoviepedia";

#[derive(Default)]
pub struct Pinoymoviepedia;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    let mut results = Vec::new();
    for card in extract_blocks(html, "article", None) {
        let Some(title) = select_first(card, "h3 > a", None) else {
            continue;
        };
        let Some(href) = select_first(card, "h3 > a", Some("href")) else {
            continue;
        };
        let mut poster = select_first(card, "div.poster img", Some("data-src"))
            .or_else(|| select_first(card, "div.poster img", Some("src")));
        if let Some(ref p) = poster {
            if p.contains(".gif") {
                if let Some(orig) = select_first(card, "div.poster img", Some("data-wpfc-original-src")) {
                    poster = Some(orig);
                }
            }
        }
        let quality = select_first(card, "span.quality", None);
        results.push(SearchResponse {
            name: title,
            url: fix_url(MAIN_URL, &href),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
            poster_url: poster.map(|p| fix_url(MAIN_URL, &p)),
            quality,
            ..Default::default()
        });
    }
    results
}

impl Provider for Pinoymoviepedia {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "fil".into(),
            supported_types: vec!["Movie".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "trending" } else { req.data.trim_matches('/') };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{path}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Trending".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search/{}", url_encode(query));
        let html = host::http_get(&url)?;
        let mut results = Vec::new();
        for item in extract_blocks(&html, "div", Some("result-item")) {
            let Some(title) = select_first(item, "div.title > a", None) else {
                continue;
            };
            let Some(href) = select_first(item, "div.title > a", Some("href")) else {
                continue;
            };
            let poster = select_first(item, "img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
            results.push(SearchResponse {
                name: title,
                url: fix_url(MAIN_URL, &href),
                api_name: NAME.into(),
                tv_type: "Movie".into(),
                poster_url: poster,
                ..Default::default()
            });
        }
        Ok(results)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.data > h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Movie".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "div.poster img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.wp-content > p", None);

        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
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
        for (idx, src) in select_all(&html, "div.pframe iframe", Some("src"))
            .into_iter()
            .enumerate()
        {
            let full = fix_url(MAIN_URL, &src);
            if full.is_empty() {
                continue;
            }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: format!("Server {}", idx + 1),
                url: full.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8: full.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Pinoymoviepedia);
