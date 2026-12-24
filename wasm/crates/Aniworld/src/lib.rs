use std::collections::HashSet;

use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://aniworld.to";
const NAME: &str = "Aniworld";

#[derive(Default)]
pub struct Aniworld;

fn show_root(url: &str) -> String {
    if let Some(idx) = url.find("/anime/stream/") {
        let rest = &url[idx + "/anime/stream/".len()..];
        let slug = rest.split(['/', '?', '#']).next().unwrap_or("");
        if !slug.is_empty() {
            return format!("{MAIN_URL}/anime/stream/{slug}");
        }
    }
    url.to_string()
}

fn parse_cards(html: &str, block_sel: &str) -> Vec<SearchResponse> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for card in extract_blocks(html, "div", Some(block_sel)) {
        let hrefs = select_all(card, "a[href]", Some("href"));
        let Some(raw_href) = hrefs.into_iter().find(|h| h.contains("/anime/") && !h.contains("/episode-")) else {
            continue;
        };
        let href = show_root(&fix_url(MAIN_URL, &raw_href));
        if !seen.insert(href.clone()) {
            continue;
        }
        let title = select_first(card, "h6", Some("title"))
            .or_else(|| select_first(card, "h3", None))
            .or_else(|| select_first(card, "h6", None))
            .or_else(|| select_first(card, "img", Some("alt")))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let poster = select_first(card, "img", Some("data-src"))
            .or_else(|| select_first(card, "img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let lower = format!("{title} {card}").to_ascii_lowercase();
        let tv_type = if lower.contains("ova") {
            "OVA"
        } else if lower.contains("movie") || lower.contains("film") {
            "AnimeMovie"
        } else {
            "Anime"
        };
        out.push(SearchResponse {
            name: title,
            url: href,
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            poster_url: poster,
            ..Default::default()
        });
    }
    out
}

fn parse_u32_after(s: &str, prefix: &str) -> Option<u32> {
    let rest = s.split(prefix).nth(1)?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

impl Provider for Aniworld {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "de".into(),
            supported_types: vec![
                "Anime".into(),
                "AnimeMovie".into(),
                "OVA".into(),
                "TvSeries".into(),
            ],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Beliebte Animes".into(), data: "beliebte-animes".into(), horizontal_images: false },
                MainPageRequest { name: "Neu".into(), data: "neu".into(), horizontal_images: false },
                MainPageRequest { name: "Action".into(), data: "genre/action".into(), horizontal_images: false },
                MainPageRequest { name: "Abenteuer".into(), data: "genre/abenteuer".into(), horizontal_images: false },
                MainPageRequest { name: "Comedy".into(), data: "genre/komoedie".into(), horizontal_images: false },
                MainPageRequest { name: "Drama".into(), data: "genre/drama".into(), horizontal_images: false },
                MainPageRequest { name: "Fantasy".into(), data: "genre/fantasy".into(), horizontal_images: false },
                MainPageRequest { name: "Romance".into(), data: "genre/romanze".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "beliebte-animes"
        } else {
            req.data.trim_start_matches('/')
        };
        let paged = data.starts_with("genre/");
        if !paged && page > 1 {
            return Ok(HomePageResponse {
                items: vec![HomePageList {
                    name: if req.name.is_empty() { "Beliebte Animes".into() } else { req.name },
                    list: vec![],
                    is_horizontal_images: req.horizontal_images,
                }],
                has_next: false,
            });
        }
        let url = if paged {
            format!("{MAIN_URL}/{data}?page={page}")
        } else {
            format!("{MAIN_URL}/{data}")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, "col-6");
        let has_next = paged && !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Beliebte Animes".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!(
            "{MAIN_URL}/suche?term={}&type=shows&tab=shows&page={page}",
            url_encode(query)
        );
        let html = host::http_get(&url)?;
        let mut res = parse_cards(&html, "cover-card");
        if res.is_empty() {
            res = parse_cards(&html, "card");
        }
        Ok(res)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let root = show_root(url);
        let html = host::http_get(&root)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "div.seriesCoverBox img", Some("data-src"))
            .or_else(|| select_first(&html, "div.seriesCoverBox img", Some("src")))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "p.seri_des", None)
            .or_else(|| og_meta(&html, "og:description"));

        let mut season_urls: Vec<String> = select_all(&html, "a[href]", Some("href"))
            .into_iter()
            .filter(|h| (h.contains("/staffel-") || h.contains("/filme")) && !h.contains("/episode-") && !h.contains("/film-"))
            .map(|h| fix_url(MAIN_URL, &h))
            .collect();
        season_urls.sort_by_key(|u| parse_u32_after(u, "/staffel-").unwrap_or(0));
        season_urls.dedup();
        if season_urls.is_empty() {
            season_urls.push(root.clone());
        }

        let mut episodes = Vec::new();
        let mut seen_ep = HashSet::new();
        for s_url in season_urls {
            let s_html = if s_url == root {
                html.clone()
            } else {
                host::http_get(&s_url).unwrap_or_default()
            };
            let is_filme = s_url.contains("/filme");
            let s_num = if is_filme {
                0
            } else {
                parse_u32_after(&s_url, "/staffel-").unwrap_or(1)
            };
            for href in select_all(&s_html, "a[href]", Some("href")) {
                if !href.contains("/episode-") && !href.contains("/film-") {
                    continue;
                }
                let full = fix_url(MAIN_URL, &href);
                if !seen_ep.insert(full.clone()) {
                    continue;
                }
                let ep_num = parse_u32_after(&full, "/episode-")
                    .or_else(|| parse_u32_after(&full, "/film-"))
                    .unwrap_or((episodes.len() + 1) as u32);
                episodes.push(Episode {
                    data: full,
                    name: Some(if is_filme {
                        format!("Film {ep_num}")
                    } else {
                        format!("Episode {ep_num}")
                    }),
                    season: Some(s_num),
                    episode: Some(ep_num),
                    ..Default::default()
                });
            }
        }

        let tv_type = if episodes.iter().all(|e| e.season == Some(0)) && episodes.len() == 1 {
            "AnimeMovie"
        } else {
            "Anime"
        };

        Ok(with_details(LoadResponse {
            name: title,
            url: root,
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
        for li in extract_blocks(&html, "li", Some("data-link-target")) {
            let Some(target) = select_first(li, "li", Some("data-link-target")) else { continue };
            let provider = select_first(li, "h4", None).unwrap_or_else(|| "Stream".into());
            if provider.eq_ignore_ascii_case("Vidoza") {
                continue;
            }
            let full = fix_url(MAIN_URL, &target);
            links.push(ExtractorLink {
                source: NAME.into(),
                name: provider,
                url: full.clone(),
                referer: data.into(),
                quality: 720,
                is_m3u8: full.contains(".m3u8"),
                ..Default::default()
            });
        }
        for btn in extract_blocks(&html, "button", Some("data-play-url")) {
            let Some(target) = select_first(btn, "button", Some("data-play-url")) else { continue };
            let provider = select_first(btn, "button", Some("data-provider-name")).unwrap_or_else(|| "Stream".into());
            let language = select_first(btn, "button", Some("data-language-label")).unwrap_or_default();
            links.push(ExtractorLink {
                source: NAME.into(),
                name: format!("{provider} {language}").trim().into(),
                url: fix_url(MAIN_URL, &target),
                referer: data.into(),
                quality: 720,
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Aniworld);
