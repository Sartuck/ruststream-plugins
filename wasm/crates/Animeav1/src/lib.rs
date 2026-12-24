use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://animeav1.com";
const NAME: &str = "AnimeAv1";

#[derive(Default)]
pub struct Animeav1;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3", None)?;
            let href = select_first(card, "a", Some("href"))?;
            let poster = select_first(card, "figure img", Some("src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let card_low = card.to_ascii_lowercase();
            let tv_type = if card_low.contains("película") || card_low.contains("pelicula") {
                "AnimeMovie"
            } else if card_low.contains("ova") {
                "OVA"
            } else {
                "Anime"
            };
            Some(SearchResponse {
                name: title,
                url: fix_url(MAIN_URL, &href),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

fn extract_quoted_urls(text: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut rest = text;
    while let Some(idx) = rest.find("https://") {
        let slice = &rest[idx..];
        let end = slice
            .find(|c: char| matches!(c, '"' | '\'' | '\\' | ' ' | '\n' | '\r' | '}' | ']'))
            .unwrap_or(slice.len());
        let u = &slice[..end];
        if !urls.iter().any(|x| x == u) {
            urls.push(u.to_string());
        }
        rest = &slice[end..];
    }
    urls
}

impl Provider for Animeav1 {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "es-mx".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "En Emision".into(),
                    data: "catalogo?status=emision".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Finalizados".into(),
                    data: "catalogo?status=finalizado".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Peliculas".into(),
                    data: "catalogo?category=pelicula".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "OVAs".into(),
                    data: "catalogo?category=ova".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Catalogo".into(),
                    data: "catalogo".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "catalogo?status=emision"
        } else {
            req.data.trim_start_matches('/')
        };
        let sep = if path.contains('?') { '&' } else { '?' };
        let url = format!("{MAIN_URL}/{path}{sep}page={page}");
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Emision".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/catalogo?search={q}")
        } else {
            format!("{MAIN_URL}/catalogo?search={q}&page={page}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "article h1", None)
            .or_else(|| select_first(&html, "h1", None))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "img.aspect-poster", Some("src"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.entry.text-lead p", None);
        let type_text = select_first(&html, "header div.text-sm", None)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let tv_type = if type_text.contains("película") || type_text.contains("pelicula") {
            "AnimeMovie"
        } else if type_text.contains("ova") {
            "OVA"
        } else {
            "Anime"
        };

        let slug = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let mut episodes = Vec::new();
        for (idx, href) in select_all(&html, "div.grid > article a", Some("href"))
            .into_iter()
            .enumerate()
        {
            let full = fix_url(MAIN_URL, &href);
            let num = full
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or((idx + 1) as u32);
            episodes.push(Episode {
                data: full,
                name: Some(format!("Episodio {num}")),
                season: Some(1),
                episode: Some(num),
                ..Default::default()
            });
        }
        if episodes.is_empty() && !slug.is_empty() {
            episodes.push(Episode {
                data: format!("{MAIN_URL}/media/{slug}/1"),
                name: Some("Episodio 1".into()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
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
        let embeds_block = between(&html, "embeds:{", "}")
            .or_else(|| between(&html, "embeds: {", "}"))
            .unwrap_or(&html);
        let mut links = Vec::new();
        for u in extract_quoted_urls(embeds_block) {
            if u.starts_with("http") {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: u.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: u.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Animeav1);
