use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://ww44.pencurimovie.baby";
const NAME: &str = "Pencurimovie";

#[derive(Default)]
pub struct Pencurimovie;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("ml-item"))
        .into_iter()
        .filter_map(|card| {
            let raw_title = select_first(card, "a", Some("oldtitle"))
                .or_else(|| select_first(card, "h2", None))?;
            let title = raw_title.split('(').next().unwrap_or(&raw_title).trim().to_string();
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "a img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
            let quality = select_first(card, "span.mli-quality", None);
            let tv_type = if href.contains("/series/") || href.contains("/tvshows/") {
                "TvSeries".into()
            } else {
                detect_tv_type(&title, &href, default_type)
            };
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                quality,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Pencurimovie {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "id".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest Movies".into(),
                    data: "movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "TV Series".into(),
                    data: "series".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Rated".into(),
                    data: "top-imdb".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() { "movies" } else { req.data.trim_matches('/') };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{data}/")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}/")
        };
        let html = host::http_get(&url)?;
        let default_type = if data.contains("series") { "TvSeries" } else { "Movie" };
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest Movies".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.mvic-desc h3", None).unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.desc p.f-desc", None);

        let mut episodes = Vec::new();
        for (s_idx, season_block) in extract_blocks(&html, "div", Some("tvseason")).into_iter().enumerate() {
            let season_num = select_first(season_block, "strong", None)
                .or_else(|| select_first(season_block, "span", None))
                .and_then(|s| parse_season_number(&s))
                .unwrap_or((s_idx + 1) as u32);
            for (e_idx, ep_a) in extract_blocks(season_block, "a", Some("href=")).into_iter().enumerate() {
                let Some(href) = select_first(ep_a, ".", Some("href")) else { continue };
                let ep_name = select_first(ep_a, ".", None);
                let ep_num = ep_name.as_deref()
                    .and_then(parse_episode_number)
                    .or_else(|| parse_episode_number(&href))
                    .unwrap_or((e_idx + 1) as u32);
                episodes.push(Episode {
                    data: fix_url(MAIN_URL, &href),
                    name: ep_name,
                    season: Some(season_num),
                    episode: Some(ep_num),
                    ..Default::default()
                });
            }
        }
        let tv_type = if !episodes.is_empty() || url.contains("/series/") { "TvSeries" } else { "Movie" };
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
        for src in select_all(&html, "div.movieplay iframe", Some("data-src")) {
            let url = fix_url(MAIN_URL, &src);
            if url.is_empty() {
                continue;
            }
            let is_m3u8 = url.contains(".m3u8");
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url,
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8,
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Pencurimovie);
