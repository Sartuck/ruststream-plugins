use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://piratexplay.cc";
const NAME: &str = "Piratexplay";

#[derive(Default)]
pub struct Piratexplay;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    let mut results = Vec::new();
    for card in extract_blocks(html, "li", None) {
        let Some(title) = select_first(card, "header h2", None) else {
            continue;
        };
        let Some(href) = select_first(card, "a", Some("href")) else {
            continue;
        };
        let poster = select_first(card, "img", Some("data-src"))
            .or_else(|| select_first(card, "img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        results.push(SearchResponse {
            name: title,
            url: fix_url(MAIN_URL, &href),
            api_name: NAME.into(),
            tv_type: "Anime".into(),
            poster_url: poster,
            ..Default::default()
        });
    }
    results
}

impl Provider for Piratexplay {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["AnimeMovie".into(), "Anime".into(), "Cartoon".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "category/popular"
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
                name: if req.name.is_empty() { "Popular".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/?s={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "header h1", None)
            .or_else(|| select_first(&html, "h1", None))
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| NAME.into());
        let poster = select_first(&html, "div.post-thumbnail img", Some("data-src"))
            .or_else(|| select_first(&html, "div.post-thumbnail img", Some("src")))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.description", None)
            .or_else(|| og_meta(&html, "og:description"));

        let mut episodes = Vec::new();
        for (idx, href) in select_all(&html, "ul.episodes li a, div.episodes a", Some("href"))
            .into_iter()
            .enumerate()
        {
            let full = fix_url(MAIN_URL, &href);
            if full.is_empty() {
                continue;
            }
            episodes.push(Episode {
                data: full,
                name: Some(format!("Episode {}", idx + 1)),
                season: Some(1),
                episode: Some((idx + 1) as u32),
                ..Default::default()
            });
        }
        let tv_type = if episodes.is_empty() { "Movie" } else { "TvSeries" };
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
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        let mut idx = 0usize;
        for attr in ["src", "data-src"] {
            for raw in select_all(&html, "iframe", Some(attr)) {
                let full = fix_url(MAIN_URL, &raw);
                if full.is_empty() || links.iter().any(|l: &ExtractorLink| l.url == full) {
                    continue;
                }
                idx += 1;
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: format!("Server {idx}"),
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 720,
                    is_m3u8: full.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Piratexplay);
