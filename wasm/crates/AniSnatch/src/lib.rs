use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://anisnatch.to";
const NAME: &str = "AniSnatch";

#[derive(Default)]
pub struct AniSnatch;

fn detect_anime_type(text: &str, default_type: &str) -> String {
    let lower = text.to_ascii_lowercase();
    if lower.contains("ova") || lower.contains("ona") || lower.contains("special") {
        "OVA".into()
    } else if lower.contains("movie") {
        "AnimeMovie".into()
    } else {
        default_type.into()
    }
}

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let mut blocks = extract_blocks(html, "div", Some("class=\"item\""));
    if blocks.is_empty() {
        blocks = extract_blocks(html, "article", None);
    }
    blocks
        .into_iter()
        .filter_map(|card| {
            let href = select_first(card, "a[href*='/anime/']", Some("href"))
                .or_else(|| select_first(card, "a", Some("href")))?;
            let title = select_first(card, "a.d-title, .title, h3, h2", None)
                .or_else(|| select_first(card, "a[title]", Some("title")))?;
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let full_url = fix_url(MAIN_URL, &href);
            let tv_type = detect_anime_type(&format!("{title} {full_url} {card}"), default_type);
            Some(SearchResponse {
                name: title,
                url: full_url,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for AniSnatch {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Recently Updated".into(), data: "updated".into(), horizontal_images: false },
                MainPageRequest { name: "Trending".into(), data: "trending".into(), horizontal_images: false },
                MainPageRequest { name: "Top Airing".into(), data: "top-airing".into(), horizontal_images: false },
                MainPageRequest { name: "Most Popular".into(), data: "popular".into(), horizontal_images: false },
                MainPageRequest { name: "Anime Movies".into(), data: "movie".into(), horizontal_images: false },
                MainPageRequest { name: "OVA".into(), data: "ova".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let key = if req.data.is_empty() { "updated" } else { req.data.trim_start_matches('/') };
        let url = if key.contains('/') || key.contains('?') {
            let sep = if key.contains('?') { '&' } else { '?' };
            format!("{MAIN_URL}/{key}{sep}page={page}")
        } else {
            format!("{MAIN_URL}/home?tab={key}&page={page}")
        };
        let default_type = match key {
            "movie" => "AnimeMovie",
            "ova" => "OVA",
            _ => "Anime",
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Recently Updated".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search?keyword={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Anime".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let tv_type = detect_anime_type(&format!("{title} {url}"), "Anime");

        let mut episodes = Vec::new();
        for (idx, href) in select_all(&html, "a[href*='/watch/'], a[href*='/video/']", Some("href"))
            .into_iter()
            .enumerate()
        {
            let full = fix_url(MAIN_URL, &href);
            let (s, e) = parse_season_episode(&full);
            let ep_num = e.unwrap_or((idx + 1) as u32);
            episodes.push(Episode {
                data: full,
                name: Some(format!("Episode {ep_num}")),
                season: Some(s.unwrap_or(1)),
                episode: Some(ep_num),
                ..Default::default()
            });
        }
        sort_and_dedup_episodes(&mut episodes);

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type,
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for src in select_all(&html, "source[src], video[src], iframe[src]", Some("src")) {
            let full = fix_url(MAIN_URL, &src);
            if full.contains(".m3u8") || full.contains(".mp4") {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: full.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(AniSnatch);
