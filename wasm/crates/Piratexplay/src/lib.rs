use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://piratexplay.cc";
const NAME: &str = "Piratexplay";

#[derive(Default)]
pub struct Piratexplay;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let mut results = Vec::new();
    for card in extract_blocks(html, "li", None) {
        let Some(title) = select_first(card, "header h2", None) else {
            continue;
        };
        let Some(href) = select_first(card, "a", Some("href")) else {
            continue;
        };
        let full_url = fix_url(MAIN_URL, &href);
        let tv_type = detect_tv_type(&title, &full_url, default_type);
        let poster = select_first(card, "img", Some("data-src"))
            .or_else(|| select_first(card, "img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        results.push(SearchResponse {
            name: title,
            url: full_url,
            api_name: NAME.into(),
            tv_type,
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
            main_pages: vec![
                MainPageRequest {
                    name: "Popular".into(),
                    data: "category/popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Latest".into(),
                    data: "category/latest".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "category/anime".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "category/movies".into(),
                    horizontal_images: false,
                },
            ],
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
        let default_type = if path.contains("movie") { "AnimeMovie" } else { "Anime" };
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Popular".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/?s={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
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
        for (idx, a_block) in extract_blocks(&html, "ul", Some("episodes"))
            .into_iter()
            .flat_map(|ul| extract_blocks(ul, "a", Some("href=")))
            .chain(extract_blocks(&html, "a", Some("href=\"/episode/")))
            .chain(extract_blocks(&html, "div", Some("episodes")).into_iter().flat_map(|d| extract_blocks(d, "a", Some("href="))))
            .enumerate()
        {
            let Some(href) = select_first(a_block, ".", Some("href")) else {
                continue;
            };
            let full = fix_url(MAIN_URL, &href);
            if full.is_empty() {
                continue;
            }
            let text = select_first(a_block, ".", None).unwrap_or_default();
            let (parsed_s, parsed_e) = parse_season_episode(&text);
            let (url_s, url_e) = parse_season_episode(&full);
            let s_num = parsed_s.or(url_s).unwrap_or(1);
            let e_num = parsed_e.or(url_e).unwrap_or((idx + 1) as u32);
            let ep_name = if text.is_empty() {
                format!("Episode {e_num}")
            } else {
                text
            };
            episodes.push(Episode {
                data: full,
                name: Some(ep_name),
                season: Some(s_num),
                episode: Some(e_num),
                ..Default::default()
            });
        }
        let default_type = if episodes.is_empty() { "AnimeMovie" } else { "Anime" };
        let tv_type = detect_tv_type(&title, url, default_type);
        if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        } else {
            sort_and_dedup_episodes(&mut episodes);
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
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
