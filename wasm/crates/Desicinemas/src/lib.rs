use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://desicinemas.to";
const NAME: &str = "Desicinemas";

#[derive(Default)]
pub struct Desicinemas;

fn parse_list(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "li", None)
        .into_iter()
        .filter_map(|item| {
            let title = select_first(item, "h2", None)?;
            let href = fix_url(MAIN_URL, &select_first(item, "a", Some("href"))?);
            let poster = select_first(item, "img", Some("data-src"))
                .or_else(|| select_first(item, "img", Some("src")))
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

impl Provider for Desicinemas {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = req.data.trim();
        let is_home = data.is_empty() || data == "/" || req.name == "Home";
        let url = if is_home {
            format!("{MAIN_URL}/")
        } else {
            let base = if data.starts_with("http") {
                data.trim_end_matches('/').to_string()
            } else {
                format!("{MAIN_URL}/{}", data.trim_matches('/'))
            };
            if page <= 1 {
                format!("{base}/")
            } else {
                format!("{base}/page/{page}/")
            }
        };
        let html = host::http_get(&url)?;
        let list = parse_list(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Home".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: !is_home,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_list(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, ".Image img", Some("data-src"))
            .or_else(|| select_first(&html, ".Image img", Some("src")))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, ".Description p", None)
            .or_else(|| og_meta(&html, "og:description"));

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
        for opt in extract_blocks(&html, "li", None) {
            if !opt.contains("OptionBx") && !opt.contains("AAIco-dns") {
                continue;
            }
            let Some(href) = select_first(opt, "a", Some("href")) else { continue };
            let name = select_first(opt, "p.AAIco-dns", None).unwrap_or_else(|| "Stream".into());
            let target = fix_url(MAIN_URL, &href);
            if let Ok(inner) = host::http_get(&target) {
                if let Some(iframe) = select_first(&inner, "iframe", Some("src")) {
                    let full = fix_url(MAIN_URL, &iframe);
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name,
                        url: full.clone(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 720,
                        is_m3u8: full.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
        if links.is_empty() {
            for iframe in select_all(&html, "iframe", Some("src")) {
                let full = fix_url(MAIN_URL, &iframe);
                if !full.is_empty() {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "Embed".into(),
                        url: full.clone(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 720,
                        is_m3u8: full.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Desicinemas);
