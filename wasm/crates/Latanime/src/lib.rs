use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://latanime.org";
const NAME: &str = "Latanime";

#[derive(Default)]
pub struct Latanime;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, ".", Some("href"))?);
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "Anime".into(),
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
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "animes?fecha=false&genero=false&letra=false&categoria=anime"
        } else {
            req.data.as_str()
        };
        let url = format!("{MAIN_URL}/{data}&p={page}");
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Anime".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/buscar?q={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h2", None).unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "h2 ~ p.my-2", None);

        let mut episodes = Vec::new();
        for (idx, a_html) in extract_blocks(&html, "a", Some("/ver/")).into_iter().enumerate() {
            let Some(href) = select_first(a_html, ".", Some("href")) else { continue };
            episodes.push(Episode {
                data: fix_url(MAIN_URL, &href),
                name: Some(format!("Episode {}", idx + 1)),
                season: Some(1),
                episode: Some((idx + 1) as u32),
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
                        source: "Zilla".into(),
                        name: "HLS".into(),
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
