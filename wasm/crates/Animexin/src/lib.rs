use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://animexin.dev";
const NAME: &str = "Animexin";

#[derive(Default)]
pub struct Animexin;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "div.bsx > a", Some("title"))?;
            let href = fix_url(MAIN_URL, &select_first(card, "div.bsx > a", Some("href"))?);
            let poster = select_first(card, "div.bsx > a img", Some("src"))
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

impl Provider for Animexin {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["AnimeMovie".into(), "Anime".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Recently Updated".into(),
                    data: "anime/?status=ongoing&order=update".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Latest Release".into(),
                    data: "anime/?status=&order=update".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "anime/?status=&order=popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Completed".into(),
                    data: "anime/?status=completed&order=update".into(),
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
            "anime/?status=ongoing&order=update"
        } else {
            req.data.trim_start_matches('/')
        };
        let sep = if path.contains('?') { '&' } else { '?' };
        let url = format!("{MAIN_URL}/{path}{sep}page={page}");
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Recently Updated".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/page/{page}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.entry-title", None).unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "div.thumb img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.entry-content", None);
        let spe = select_first(&html, ".spe", None).unwrap_or_default();
        let is_movie = spe.contains("Movie");

        let mut episodes = Vec::new();
        if is_movie {
            let href = select_first(&html, "div.eplister > ul > li a", Some("href"))
                .map(|h| fix_url(MAIN_URL, &h))
                .unwrap_or_else(|| url.to_string());
            episodes.push(Episode {
                data: href,
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        } else {
            let list_html = extract_blocks(&html, "div", Some("eplister")).into_iter().next().unwrap_or(&html);
            for (idx, li) in extract_blocks(list_html, "li", None).into_iter().enumerate() {
                if !li.contains("epl-num") && !li.contains("epl-title") {
                    continue;
                }
                let Some(href) = select_first(li, "a", Some("href")) else { continue };
                let ep_text = select_first(li, "div.epl-num", None);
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
        }

        let tv_type = if is_movie { "AnimeMovie" } else { "Anime" };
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
        let encoded_opts = select_all(&html, ".mobius option", Some("value"));
        let mut links = Vec::new();
        for b64 in encoded_opts {
            let trimmed = b64.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(decoded) = host::base64_decode(trimmed) else { continue };
            let Some(src) = select_first(&decoded, "iframe", Some("src")) else { continue };
            let raw_url = fix_url(MAIN_URL, &src);
            if raw_url.is_empty() {
                continue;
            }
            let is_m3u8 = raw_url.contains(".m3u8");
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url: raw_url,
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8,
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Animexin);
