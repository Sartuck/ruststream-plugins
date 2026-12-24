use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://banglaplex.one";
const NAME: &str = "BanglaPlex";

#[derive(Default)]
pub struct BanglaPlex;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("col-md-2"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "div.movie-img > div.movie-title > h3 > a", None)?;
            let href = fix_url(
                MAIN_URL,
                &select_first(card, "div.movie-img > div.movie-title > h3 > a", Some("href"))?,
            );
            let style = select_first(card, "div > div.latest-movie-img-container", Some("style"));
            let poster = style
                .as_deref()
                .and_then(|s| between(s, "url('", "')"))
                .map(|p| fix_url(MAIN_URL, p));
            let quality = select_first(card, "span.label.label-primary", None)
                .or_else(|| extract_quality(&title));
            let tv_type = detect_tv_type(&title, &href, default_type);
            let year = extract_year(&title);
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

impl Provider for BanglaPlex {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "bn".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Trending".into(), data: "#hot".into(), horizontal_images: false },
                MainPageRequest { name: "Latest Movies".into(), data: "movies".into(), horizontal_images: false },
                MainPageRequest { name: "Bangla Movies".into(), data: "genre/bangla-movies".into(), horizontal_images: false },
                MainPageRequest { name: "Hindi Movies".into(), data: "genre/hindi-movies".into(), horizontal_images: false },
                MainPageRequest { name: "South Indian".into(), data: "genre/south-indian".into(), horizontal_images: false },
                MainPageRequest { name: "TV Series".into(), data: "tv-series".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() { "#hot" } else { req.data.as_str() };
        if data == "#hot" && page > 1 {
            return Ok(HomePageResponse {
                items: vec![HomePageList {
                    name: if req.name.is_empty() { "Trending".into() } else { req.name },
                    list: vec![],
                    is_horizontal_images: req.horizontal_images,
                }],
                has_next: false,
            });
        }
        let url = if data == "#hot" {
            MAIN_URL.to_string()
        } else if page <= 1 {
            format!("{MAIN_URL}/{}.html", data.trim_start_matches('/'))
        } else {
            format!("{MAIN_URL}/{}/{page}.html", data.trim_start_matches('/'))
        };
        let default_type = if data.contains("tv-series") { "TvSeries" } else { "Movie" };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = data != "#hot" && !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Trending".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/search?q={q}")
        } else {
            format!("{MAIN_URL}/search?q={q}&per_page={}", page * 12)
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let raw_title = og_meta(&html, "og:title").unwrap_or_else(|| "Untitled".into());
        let title = raw_title
            .split(" | Watch Online")
            .next()
            .unwrap_or(&raw_title)
            .trim()
            .to_string();
        let poster = select_first(&html, "#info > div > div > img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));
        let mut tv_type = detect_tv_type(&title, url, "Movie");

        let mut episodes = Vec::new();
        if tv_type != "Movie" {
            for (idx, ep_block) in extract_blocks(&html, "a", Some("btn-"))
                .into_iter()
                .chain(extract_blocks(&html, "a", Some("ep")))
                .enumerate()
            {
                if let Some(href) = select_first(ep_block, "a", Some("href")) {
                    let full = fix_url(MAIN_URL, &href);
                    if full.is_empty() || full.starts_with('#') || full == url {
                        continue;
                    }
                    let label = select_first(ep_block, "a", None).unwrap_or_default();
                    let (s, e) = parse_season_episode(&label);
                    if e.is_some() || label.to_ascii_lowercase().contains("episode") {
                        episodes.push(Episode {
                            data: full,
                            name: if label.is_empty() { None } else { Some(label) },
                            season: Some(s.unwrap_or(1)),
                            episode: Some(e.unwrap_or((idx + 1) as u32)),
                            ..Default::default()
                        });
                    }
                }
            }
            sort_and_dedup_episodes(&mut episodes);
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
                    name: "Download".into(),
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
        for src in select_all(&html, "div.video-embed-container > iframe", Some("src")) {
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
        for dl in select_all(&html, "#download a", Some("href")) {
            let full = fix_url(MAIN_URL, &dl);
            if !full.is_empty() && !full.starts_with('#') {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Download".into(),
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 720,
                    is_m3u8: full.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(BanglaPlex);
