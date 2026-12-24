use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://movienestbd.best";
const NAME: &str = "MovieNestBD";

#[derive(Default)]
pub struct MovieNestBD;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", Some("movie-card"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3", None)
                .or_else(|| select_first(card, "img", Some("alt")))?;
            let href = fix_url(MAIN_URL, &select_first(card, ".", Some("href"))?);
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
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

/// Player addresses the page keeps in its inline script, e.g. `"https:\/\/embed.jiofiles.pics\/<id>"`.
fn script_player_urls(html: &str) -> Vec<String> {
    let mut urls: Vec<String> = html
        .split('"')
        .filter(|s| s.starts_with("https:\\/\\/embed."))
        .map(|s| s.replace("\\/", "/"))
        .collect();
    urls.dedup();
    urls
}

impl Provider for MovieNestBD {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "bn".into(),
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
                    data: "tv-shows".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "anime".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Bollywood".into(),
                    data: "category/bollywood".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Hollywood".into(),
                    data: "category/hollywood".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "South Indian".into(),
                    data: "category/south-indian".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() { "movies" } else { req.data.trim_matches('/') };
        let url = format!("{MAIN_URL}/{data}/?page={page}");
        let default_type = if data.contains("tv") || data.contains("series") {
            "TvSeries"
        } else if data.contains("anime") {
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
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let mut tv_type = detect_tv_type(&title, url, "Movie");

        let mut episodes = if tv_type != "Movie" || html.contains("episode") {
            let mut eps = Vec::new();
            for (idx, href) in select_all(&html, "a[href*=\"episode\"], a[href*=\"/watch/\"]", Some("href"))
                .into_iter()
                .enumerate()
            {
                let full = fix_url(MAIN_URL, &href);
                if full.is_empty() || full == url {
                    continue;
                }
                let (s, e) = parse_season_episode(&full);
                if e.is_some() {
                    eps.push(Episode {
                        data: full,
                        name: Some(format!("S{:02}E{:02}", s.unwrap_or(1), e.unwrap_or((idx + 1) as u32))),
                        season: Some(s.unwrap_or(1)),
                        episode: Some(e.unwrap_or((idx + 1) as u32)),
                        ..Default::default()
                    });
                }
            }
            sort_and_dedup_episodes(&mut eps);
            eps
        } else {
            Vec::new()
        };

        if episodes.len() > 1 && tv_type == "Movie" {
            tv_type = "TvSeries".into();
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
                    quality: 720,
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
            .chain(script_player_urls(&html))
        {
            let u = fix_url(MAIN_URL, &src);
            if u.is_empty() { continue; }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url: u.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(MovieNestBD);
