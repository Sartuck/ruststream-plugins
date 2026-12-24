use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://chikianimation.com";
const NAME: &str = "Chikianimation";

#[derive(Default)]
pub struct Chikianimation;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", Some("bs"))
        .into_iter()
        .filter_map(|card| {
            let href = fix_url(MAIN_URL, &select_first(card, "div.bsx a", Some("href"))?);
            let title = select_first(card, "div.bsx a", Some("title"))
                .or_else(|| select_first(card, "div.bsx .tt", None))
                .or_else(|| select_first(card, "div.bsx a", None))?;
            let poster = select_first(card, "div.limit img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("data-src")))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let typez = select_first(card, ".typez", None).unwrap_or_default().to_ascii_lowercase();
            let tv_type = if typez.contains("movie") || title.to_ascii_lowercase().contains("movie") {
                "AnimeMovie"
            } else {
                default_type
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

fn parse_first_u32(s: &str) -> Option<u32> {
    let mut digits = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }
    digits.parse().ok()
}

impl Provider for Chikianimation {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "zh".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Recently Updated".into(), data: "anime/?status=&type=&order=update".into(), horizontal_images: false },
                MainPageRequest { name: "Popular".into(), data: "anime/?status=&type=&order=popular".into(), horizontal_images: false },
                MainPageRequest { name: "Ongoing".into(), data: "anime/?status=ongoing&type=&order=update".into(), horizontal_images: false },
                MainPageRequest { name: "Completed".into(), data: "anime/?status=completed&type=&order=update".into(), horizontal_images: false },
                MainPageRequest { name: "Movies".into(), data: "anime/?status=&type=movie&order=update".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "anime/?status=&type=&order=update"
        } else {
            req.data.trim_start_matches('/')
        };
        let url = if data.contains('?') {
            format!("{MAIN_URL}/{data}&page={page}")
        } else if page <= 1 {
            format!("{MAIN_URL}/{}", data.trim_end_matches('/'))
        } else {
            format!("{MAIN_URL}/{}/page/{page}/", data.trim_end_matches('/'))
        };
        let default_type = if data.contains("type=movie") { "AnimeMovie" } else { "Anime" };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Recently Updated".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/page/{page}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.entry-title, h1", None).unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "div.thumb img, .thumb img", Some("data-src"))
            .or_else(|| select_first(&html, "div.thumb img, .thumb img", Some("src")))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(
            &html,
            "div.entry-content[itemprop=description], div.synp .entry-content, div.entry-content",
            None,
        );

        let mut episodes = Vec::new();
        let list_html = extract_blocks(&html, "div", Some("eplister")).into_iter().next().unwrap_or(&html);
        for (idx, li) in extract_blocks(list_html, "li", None).into_iter().enumerate() {
            if !li.contains("epl-num") && !li.contains("num-epi") && !li.contains("epl-title") {
                continue;
            }
            let Some(href) = select_first(li, "a", Some("href")) else { continue };
            let ep_text = select_first(li, ".epl-num, .num-epi", None);
            let ep_num = ep_text
                .as_deref()
                .and_then(parse_first_u32)
                .unwrap_or((idx + 1) as u32);
            episodes.push(Episode {
                data: fix_url(MAIN_URL, &href),
                name: ep_text,
                season: Some(1),
                episode: Some(ep_num),
                ..Default::default()
            });
        }
        episodes.reverse();

        let spe_text = select_first(&html, ".spe", None).unwrap_or_default().to_ascii_lowercase();
        let is_movie = episodes.is_empty() || spe_text.contains("type: movie");
        if is_movie {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: if is_movie { "AnimeMovie".into() } else { "Anime".into() },
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for b64 in select_all(&html, ".mobius option, select.mirror option", Some("value")) {
            let trimmed = b64.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(decoded) = host::base64_decode(trimmed) {
                if let Some(src) = select_first(&decoded, "iframe", Some("src")) {
                    let full = fix_url(MAIN_URL, &src);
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
        if links.is_empty() {
            for src in select_all(&html, "#pembed iframe, .player iframe, iframe", Some("src")) {
                let full = fix_url(MAIN_URL, &src);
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

export_provider!(Chikianimation);
