use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://animedekho.tv";
const NAME: &str = "Anime Dekho";

#[derive(Default)]
pub struct AnimeDekhoProvider;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", Some("dgt-card"))
        .into_iter()
        .filter_map(|card| {
            let href = select_first(card, "a", Some("href"))?;
            let title = select_first(card, "div.dgt-card__title", None)?;
            let poster = select_first(card, "div.dgt-card__poster img", Some("data-src"))
                .or_else(|| select_first(card, "div.dgt-card__poster img", Some("src")))
                .filter(|s| !s.contains("data:image"))
                .map(|p| fix_url(MAIN_URL, &p));
            let card_low = select_first(card, ".", None).unwrap_or_default().to_ascii_lowercase();
            let href_low = href.to_ascii_lowercase();
            let tv_type = if href_low.contains("/movie") || card_low.contains("movie") {
                "AnimeMovie"
            } else if href_low.contains("/cartoon") || card_low.contains("cartoon") {
                "Cartoon"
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

impl Provider for AnimeDekhoProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec![
                "Cartoon".into(),
                "Anime".into(),
                "AnimeMovie".into(),
                "Movie".into(),
                "TvSeries".into(),
            ],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Recently Added".into(),
                    data: "/browse/?sort=latest".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "/browse/?type=anime&sort=latest".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Cartoon".into(),
                    data: "/browse/?type=cartoon&sort=latest".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "/browse/?type=movie&sort=latest".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "/browse/?sort=popular".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "/browse/?sort=latest".to_string()
        } else if req.data.starts_with('/') {
            req.data
        } else {
            format!("/{}", req.data)
        };
        let url = if data.contains("/browse/?") {
            if page <= 1 {
                format!("{MAIN_URL}{data}")
            } else {
                format!("{MAIN_URL}{data}&pg={page}")
            }
        } else if page <= 1 {
            format!("{MAIN_URL}{data}")
        } else {
            format!("{MAIN_URL}{}page/{page}/", if data.ends_with('/') { data } else { format!("{data}/") })
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        let has_next = select_first(&html, "a.next.page-numbers", Some("href")).is_some();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Recently Added".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "span.dgt-titletext", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "p.dgt-overview", None)
            .or_else(|| og_meta(&html, "og:description"));
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));

        let mut episodes = Vec::new();
        for (idx, href) in select_all(&html, "a[href*='/episode/'], a.dgt-ep", Some("href"))
            .into_iter()
            .enumerate()
        {
            let full = fix_url(MAIN_URL, &href);
            let (s, e) = parse_season_episode(&full);
            let s_num = s.unwrap_or(1);
            let e_num = e.unwrap_or((idx + 1) as u32);
            episodes.push(Episode {
                data: full,
                name: Some(format!("S{s_num:02}E{e_num:02}")),
                season: Some(s_num),
                episode: Some(e_num),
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
            "Movie".into()
        } else {
            detect_tv_type(&title, url, "Anime")
        };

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
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for src in select_all(&html, "iframe", Some("src")) {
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

export_provider!(AnimeDekhoProvider);
