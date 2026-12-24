use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://animenosub.to";
const NAME: &str = "Animenosub";

#[derive(Default)]
pub struct Animenosub;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let href = fix_url(MAIN_URL, &select_first(card, "div.bsx > a", Some("href"))?);
            let title = select_first(card, "div.bsx > a", Some("title"))
                .or_else(|| select_first(card, "div.bsx > a .tt", None))?;
            let poster = select_first(card, "div.bsx > a img", Some("data-src"))
                .or_else(|| select_first(card, "div.bsx > a img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let typez = select_first(card, "div.typez", None)
                .unwrap_or_default()
                .to_ascii_lowercase();
            let tv_type = if typez.contains("movie") {
                "AnimeMovie"
            } else if typez.contains("ova") {
                "OVA"
            } else {
                "Anime"
            };
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

fn extract_iframe_src(decoded: &str) -> Option<String> {
    select_first(decoded, "iframe", Some("src"))
        .or_else(|| select_first(decoded, "iframe", Some("data-src")))
        .or_else(|| between(decoded, "src=\"", "\"").map(str::to_string))
        .or_else(|| between(decoded, "src='", "'").map(str::to_string))
        .filter(|s| !s.is_empty())
}

impl Provider for Animenosub {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest".into(),
                    data: "anime/?status=&type=&order=update".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Ongoing".into(),
                    data: "anime/?status=ongoing&type=&order=update".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "anime/?status=&type=&order=popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Completed".into(),
                    data: "anime/?status=completed&type=&order=update".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "anime/?status=&type=movie&order=update".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "anime/?status=&type=&order=update"
        } else {
            req.data.trim_start_matches('/')
        };
        let sep = if path.contains('?') { '&' } else { '?' };
        let url = format!("{MAIN_URL}/{path}{sep}page={page}");
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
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
        let title = select_first(&html, "h1.entry-title", None)
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "div.thumb img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.entry-content", None);
        let spe = select_first(&html, ".spe", None).unwrap_or_default();
        let is_movie = spe.contains("Movie");
        let is_ova = spe.contains("OVA");

        let mut episodes = Vec::new();
        let list_html = extract_blocks(&html, "div", Some("eplister"))
            .into_iter()
            .next()
            .unwrap_or("");

        for (idx, li) in extract_blocks(list_html, "li", None).into_iter().enumerate() {
            let Some(href) = select_first(li, "a", Some("href")) else {
                continue;
            };
            let ep_num_str = select_first(li, ".epl-num", None);
            let ep_title = select_first(li, ".epl-title", None);
            let ep_num = ep_num_str
                .as_deref()
                .and_then(|s| s.trim().parse::<u32>().ok())
                .unwrap_or((idx + 1) as u32);
            let name = match (ep_num_str, ep_title) {
                (Some(n), Some(t)) => Some(format!("Episode {n} - {t}")),
                (Some(n), None) => Some(format!("Episode {n}")),
                (None, Some(t)) => Some(t),
                (None, None) => None,
            };
            episodes.push(Episode {
                data: fix_url(MAIN_URL, &href),
                name,
                season: Some(1),
                episode: Some(ep_num),
                ..Default::default()
            });
        }
        episodes.reverse();

        if is_movie && episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        }

        let tv_type = if is_movie {
            "AnimeMovie"
        } else if is_ova {
            "OVA"
        } else {
            "Anime"
        };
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
        let mut values = select_all(&html, ".mobius select.mirror option", Some("value"));
        let mut labels = select_all(&html, ".mobius select.mirror option", None);
        if values.is_empty() {
            values = select_all(&html, ".mobius option", Some("value"));
            labels = select_all(&html, ".mobius option", None);
        }

        for (idx, val) in values.into_iter().enumerate() {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(decoded) = host::base64_decode(trimmed) else {
                continue;
            };
            let Some(raw_src) = extract_iframe_src(&decoded) else {
                continue;
            };
            let src = fix_url(MAIN_URL, &raw_src);
            if src.is_empty() {
                continue;
            }
            let label = labels
                .get(idx)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| NAME.into());
            links.push(ExtractorLink {
                source: NAME.into(),
                name: label,
                url: src.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 1080,
                is_m3u8: src.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Animenosub);
