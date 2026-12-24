use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://latanime.org";
const NAME: &str = "Latanime";

#[derive(Default)]
pub struct Latanime;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, ".", Some("href"))?);
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let lower_card = card.to_ascii_lowercase();
            let tv_type = if lower_card.contains("pelicula") || lower_card.contains("película") {
                "AnimeMovie".into()
            } else {
                default_type.into()
            };
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Latanime {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "es-mx".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "Movie".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Animes".into(),
                    data: "animes?fecha=false&genero=false&letra=false&categoria=anime".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Películas".into(),
                    data: "animes?fecha=false&genero=false&letra=false&categoria=pelicula".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "En Emisión".into(),
                    data: "animes?fecha=false&genero=false&letra=false&categoria=emision".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Acción".into(),
                    data: "animes?fecha=false&genero=accion&letra=false&categoria=false".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Aventura".into(),
                    data: "animes?fecha=false&genero=aventura&letra=false&categoria=false".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Comedia".into(),
                    data: "animes?fecha=false&genero=comedia&letra=false&categoria=false".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Fantasía".into(),
                    data: "animes?fecha=false&genero=fantasia&letra=false&categoria=false".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Romance".into(),
                    data: "animes?fecha=false&genero=romance&letra=false&categoria=false".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "animes?fecha=false&genero=false&letra=false&categoria=anime"
        } else {
            req.data.trim_start_matches('/')
        };
        let sep = if data.contains('?') { "&" } else { "?" };
        let url = format!("{MAIN_URL}/{data}{sep}p={page}");
        let html = host::http_get(&url)?;
        let default_type = if data.contains("categoria=pelicula") {
            "AnimeMovie"
        } else {
            "Anime"
        };
        let list = parse_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Animes".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/buscar?q={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h2", None).unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "h2 ~ p.my-2", None);

        let mut episodes = Vec::new();
        for (idx, a_html) in extract_blocks(&html, "a", Some("/ver/")).into_iter().enumerate() {
            let Some(href) = select_first(a_html, ".", Some("href")) else { continue };
            let full = fix_url(MAIN_URL, &href);
            let label = select_first(a_html, ".", None).unwrap_or_default();
            let (s, e) = parse_season_episode(&format!("{label} {full}"));
            let ep_num = e.unwrap_or((idx + 1) as u32);
            episodes.push(Episode {
                data: full,
                name: if label.is_empty() {
                    Some(format!("Episode {ep_num}"))
                } else {
                    Some(label)
                },
                season: Some(s.unwrap_or(1)),
                episode: Some(ep_num),
                ..Default::default()
            });
        }
        let tv_type = if episodes.len() <= 1 { "AnimeMovie" } else { "Anime" };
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
        let encoded_players = select_all(&html, "#play-video a", Some("data-player"));
        let mut links = Vec::new();
        for b64 in encoded_players {
            let Ok(decoded) = host::base64_decode(&b64) else { continue };
            let raw_url = decoded.split('=').nth(1).unwrap_or(&decoded).trim().to_string();
            if raw_url.is_empty() {
                continue;
            }
            if raw_url.contains("player.zilla-networks.com") {
                if let Some(id) = raw_url.rsplit('/').next() {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "Zilla".into(),
                        url: format!("https://player.zilla-networks.com/m3u8/{id}"),
                        referer: format!("{raw_url}/"),
                        quality: 1080,
                        is_m3u8: true,
                        ..Default::default()
                    });
                }
            } else {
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
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Latanime);
