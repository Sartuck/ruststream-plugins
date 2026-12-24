use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://m1.multimovies.bar";
const NAME: &str = "MultiMovies";

#[derive(Default)]
pub struct MultiMoviesProvider;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, ".poster-caption a, .details .title a, .data h3 a, h3, h2", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src"))
                .or_else(|| select_first(card, "img", Some("data-src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = detect_tv_type(&title, &href, default_type);
            let year = extract_year(&title);
            let quality = extract_quality(&title);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                quality,
                year,
            })
        })
        .collect()
}

impl Provider for MultiMoviesProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Movies".into(),
                    data: "movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "TV Shows".into(),
                    data: "tvshows".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Bollywood".into(),
                    data: "genre/bollywood".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hollywood".into(),
                    data: "genre/hollywood".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "South Indian".into(),
                    data: "genre/south-indian".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "genre/anime".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Netflix".into(),
                    data: "network/netflix".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Amazon Prime".into(),
                    data: "network/amazon-prime".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "movies" } else { req.data.trim_matches('/') };
        let url = format!("{MAIN_URL}/{path}/page/{page}/");
        let default_type = if path.contains("tvshows") || path.contains("network/") {
            "TvSeries"
        } else if path.contains("anime") {
            "Anime"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Movies".into() } else { req.name },
                list: parse_cards(&html, default_type),
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search?q={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.cinejoy-detail-title, h1", None).unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, ".poster img, .watch-hero img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let mut tv_type = detect_tv_type(&title, url, "Movie");

        let mut episodes = Vec::new();
        for season_block in extract_blocks(&html, "div", Some("se-c")) {
            let s_num = select_first(season_block, "span.se-t", None)
                .and_then(|t| t.trim().parse::<u32>().ok())
                .or_else(|| parse_season_number(season_block))
                .unwrap_or(1);
            for (idx, ep_block) in extract_blocks(season_block, "li", None).into_iter().enumerate() {
                if let Some(ep_href) = select_first(ep_block, "a", Some("href")) {
                    let ep_name = select_first(ep_block, "a", None);
                    let ep_num = select_first(ep_block, "div.numerando", None)
                        .and_then(|n| n.split('-').nth(1).and_then(|s| s.trim().parse::<u32>().ok()))
                        .or_else(|| ep_name.as_deref().and_then(parse_episode_number))
                        .unwrap_or((idx + 1) as u32);
                    episodes.push(Episode {
                        data: fix_url(MAIN_URL, &ep_href),
                        name: ep_name.or_else(|| Some(format!("S{s_num:02}E{ep_num:02}"))),
                        season: Some(s_num),
                        episode: Some(ep_num),
                        ..Default::default()
                    });
                }
            }
        }
        if episodes.is_empty() && tv_type != "Movie" {
            for (idx, href) in select_all(&html, "a[href*=\"/episodes/\"]", Some("href"))
                .into_iter()
                .enumerate()
            {
                let full = fix_url(MAIN_URL, &href);
                let (s, e) = parse_season_episode(&full);
                episodes.push(Episode {
                    data: full,
                    name: Some(format!("S{:02}E{:02}", s.unwrap_or(1), e.unwrap_or((idx + 1) as u32))),
                    season: Some(s.unwrap_or(1)),
                    episode: Some(e.unwrap_or((idx + 1) as u32)),
                    ..Default::default()
                });
            }
        }
        if episodes.is_empty() {
            (tv_type, episodes) = wp_type_and_episodes(&title, url, &html, MAIN_URL, &[]);
        }
        if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        } else {
            if episodes.len() > 1 && tv_type == "Movie" {
                tv_type = "TvSeries".into();
            }
            sort_and_dedup_episodes(&mut episodes);
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type,
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let mut links = Vec::new();
        if data.trim_start().starts_with('[') {
            for u in parse_link_data(data) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Embed".into(),
                    url: u.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: u.contains(".m3u8"),
                    ..Default::default()
                });
            }
            return Ok(resolve_links_list(links, MAIN_URL));
        }

        let html = host::http_get(data)?;
        for src in select_all(&html, "iframe", Some("src"))
            .into_iter()
            .chain(select_all(&html, "iframe", Some("data-src")))
            .chain(select_all(&html, ".server-chip[data-url]", Some("data-url")))
        {
            let u = fix_url(MAIN_URL, &src);
            if u.is_empty() || src == "about:blank" { continue; }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url: u.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 1080,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(MultiMoviesProvider);
