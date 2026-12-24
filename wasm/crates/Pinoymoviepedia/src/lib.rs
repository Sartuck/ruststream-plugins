use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://pinoymoviepedia.ru";
const NAME: &str = "Pinoymoviepedia";

#[derive(Default)]
pub struct Pinoymoviepedia;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let mut results = Vec::new();
    for card in extract_blocks(html, "article", None) {
        let Some(title) = select_first(card, "h3 > a", None) else {
            continue;
        };
        let Some(href) = select_first(card, "h3 > a", Some("href")) else {
            continue;
        };
        let mut poster = select_first(card, "div.poster img", Some("data-src"))
            .or_else(|| select_first(card, "div.poster img", Some("src")));
        if let Some(ref p) = poster {
            if p.contains(".gif") {
                if let Some(orig) = select_first(card, "div.poster img", Some("data-wpfc-original-src")) {
                    poster = Some(orig);
                }
            }
        }
        let quality = select_first(card, "span.quality", None);
        let full_url = fix_url(MAIN_URL, &href);
        let tv_type = if full_url.contains("/tvshows/") || full_url.contains("/series/") {
            "TvSeries".into()
        } else {
            default_type.into()
        };
        results.push(SearchResponse {
            name: title,
            url: full_url,
            api_name: NAME.into(),
            tv_type,
            poster_url: poster.map(|p| fix_url(MAIN_URL, &p)),
            quality,
            ..Default::default()
        });
    }
    results
}

impl Provider for Pinoymoviepedia {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "fil".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Trending".into(),
                    data: "trending".into(),
                    horizontal_images: false,
                },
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
                    name: "Top Rated".into(),
                    data: "ratings".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "trending" } else { req.data.trim_matches('/') };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{path}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let html = host::http_get(&url)?;
        let default_type = if path.contains("tvshow") || path.contains("series") {
            "TvSeries"
        } else {
            "Movie"
        };
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Trending".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search/{}", url_encode(query));
        let html = host::http_get(&url)?;
        let mut results = Vec::new();
        for item in extract_blocks(&html, "div", Some("result-item")) {
            let Some(title) = select_first(item, "div.title > a", None) else {
                continue;
            };
            let Some(href) = select_first(item, "div.title > a", Some("href")) else {
                continue;
            };
            let full_url = fix_url(MAIN_URL, &href);
            let tv_type = if full_url.contains("/tvshows/") || full_url.contains("/series/") {
                "TvSeries"
            } else {
                "Movie"
            };
            let poster = select_first(item, "img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
            results.push(SearchResponse {
                name: title,
                url: full_url,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            });
        }
        Ok(results)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.data > h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Movie".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "div.poster img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.wp-content > p", None);

        let mut episodes = Vec::new();
        for (s_idx, se_block) in extract_blocks(&html, "div", Some("se-c")).into_iter().enumerate() {
            let season_num = select_first(se_block, "span.se-t", None)
                .and_then(|s| s.trim().parse::<u32>().ok().or_else(|| parse_season_number(&s)))
                .unwrap_or((s_idx + 1) as u32);
            for (e_idx, li) in extract_blocks(se_block, "li", None).into_iter().enumerate() {
                let Some(href) = select_first(li, "div.episodiotitle a", Some("href"))
                    .or_else(|| select_first(li, "a", Some("href")))
                else {
                    continue;
                };
                let full_ep = fix_url(MAIN_URL, &href);
                if full_ep.is_empty() {
                    continue;
                }
                let ep_name = select_first(li, "div.episodiotitle a", None)
                    .or_else(|| select_first(li, "a", None));
                let numerando = select_first(li, "div.numerando", None).unwrap_or_default();
                let (num_s, num_e) = if let Some((s_str, e_str)) = numerando.split_once('-') {
                    (s_str.trim().parse::<u32>().ok(), e_str.trim().parse::<u32>().ok())
                } else {
                    (None, None)
                };
                let s_num = num_s.unwrap_or(season_num);
                let e_num = num_e
                    .or_else(|| ep_name.as_deref().and_then(parse_episode_number))
                    .unwrap_or((e_idx + 1) as u32);
                episodes.push(Episode {
                    data: full_ep,
                    name: ep_name.or_else(|| Some(format!("Episode {e_num}"))),
                    season: Some(s_num),
                    episode: Some(e_num),
                    ..Default::default()
                });
            }
        }
        let is_series = !episodes.is_empty() || url.contains("/tvshows/") || url.contains("/series/");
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
            tv_type: if is_series { "TvSeries".into() } else { "Movie".into() },
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for (idx, src) in select_all(&html, "div.pframe iframe", Some("src"))
            .into_iter()
            .enumerate()
        {
            let full = fix_url(MAIN_URL, &src);
            if full.is_empty() {
                continue;
            }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: format!("Server {}", idx + 1),
                url: full.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8: full.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Pinoymoviepedia);
