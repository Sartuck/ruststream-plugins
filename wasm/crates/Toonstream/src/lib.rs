use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://toonstream.us";
const NAME: &str = "Toonstream";

#[derive(Default)]
pub struct Toonstream;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let container = between(html, "id=\"movies-a\"", "</ul>").unwrap_or(html);
    extract_blocks(container, "li", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "article h2.entry-title, h2.entry-title", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a.lnk-blk", Some("href"))?);
            let poster = select_first(card, ".post-thumbnail img", Some("data-src"))
                .or_else(|| select_first(card, ".post-thumbnail img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = if href.contains("/movies/") {
                "Movie".to_string()
            } else {
                detect_tv_type(&title, &href, default_type)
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

fn extract_from_embed(embed_url: &str, referer: &str) -> Option<ExtractorLink> {
    let lower = embed_url.to_ascii_lowercase();
    if lower.contains(".m3u8") || lower.contains(".mp4") {
        return Some(ExtractorLink {
            source: NAME.into(),
            name: NAME.into(),
            url: embed_url.into(),
            referer: referer.into(),
            quality: 720,
            is_m3u8: lower.contains(".m3u8"),
            ..Default::default()
        });
    }
    let html = host::http_get(embed_url).ok()?;
    let media = og_meta(&html, "og:video:url")
        .or_else(|| select_first(&html, "video source", Some("src")))
        .or_else(|| select_first(&html, "source", Some("src")))
        .or_else(|| between(&html, "file:\"", "\"").map(str::to_string))
        .or_else(|| between(&html, "file: \"", "\"").map(str::to_string))
        .or_else(|| {
            select_first(&html, "iframe", Some("src")).and_then(|inner| {
                let inner_url = fix_url(embed_url, &inner);
                let inner_html = host::http_get(&inner_url).ok()?;
                og_meta(&inner_html, "og:video:url")
                    .or_else(|| select_first(&inner_html, "video source", Some("src")))
                    .or_else(|| between(&inner_html, "file:\"", "\"").map(str::to_string))
            })
        })?;
    let fixed = fix_url(embed_url, &media);
    Some(ExtractorLink {
        source: NAME.into(),
        name: NAME.into(),
        url: fixed.clone(),
        referer: embed_url.into(),
        quality: 720,
        is_m3u8: fixed.to_ascii_lowercase().contains(".m3u8"),
        ..Default::default()
    })
}

impl Provider for Toonstream {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec![
                "Anime".into(),
                "Cartoon".into(),
                "Movie".into(),
                "TvSeries".into(),
            ],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Series".into(),
                    data: "series".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Cartoon".into(),
                    data: "category/cartoon".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "category/anime".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "series"
        } else {
            req.data.trim_matches('/')
        };
        let url = if path.starts_with("category/") {
            if page <= 1 {
                format!("{MAIN_URL}/{path}/")
            } else {
                format!("{MAIN_URL}/{path}/page/{page}/")
            }
        } else {
            format!("{MAIN_URL}/{path}?type=all&page={page}")
        };
        let default_type = if path == "movies" {
            "Movie"
        } else if path.contains("cartoon") {
            "Cartoon"
        } else {
            "Anime"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = !select_all(&html, "a.page-link", Some("href")).is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Series".into()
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
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/?s={q}")
        } else {
            format!("{MAIN_URL}/page/{page}/?s={q}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.entry-title", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, ".post-thumbnail img", Some("data-src"))
            .or_else(|| select_first(&html, ".post-thumbnail img", Some("src")))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.description p", None)
            .or_else(|| og_meta(&html, "og:description"));

        let mut episodes = Vec::new();
        for (idx, ep_block) in extract_blocks(&html, "article", Some("episodes"))
            .into_iter()
            .enumerate()
        {
            let Some(href) = select_first(ep_block, "a.lnk-blk", Some("href")) else {
                continue;
            };
            let full = fix_url(MAIN_URL, &href);
            let ep_name = select_first(ep_block, "h2.entry-title", None)
                .unwrap_or_else(|| format!("Episode {}", idx + 1));
            let (s, e) = parse_season_episode(&format!("{ep_name} {full}"));
            episodes.push(Episode {
                data: full,
                name: Some(ep_name),
                season: Some(s.unwrap_or(1)),
                episode: Some(e.unwrap_or((idx + 1) as u32)),
                ..Default::default()
            });
        }
        sort_and_dedup_episodes(&mut episodes);

        let tv_type = if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
            "Movie"
        } else {
            "TvSeries"
        };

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
        for src in select_all(&html, "#aa-options iframe", Some("src"))
            .into_iter()
            .chain(select_all(&html, "#aa-options iframe", Some("data-src")))
        {
            let full = fix_url(MAIN_URL, &src);
            if full.is_empty() {
                continue;
            }
            if let Some(link) = extract_from_embed(&full, data) {
                links.push(link);
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Toonstream);
