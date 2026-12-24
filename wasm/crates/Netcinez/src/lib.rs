use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://netcine.cv";
const NAME: &str = "Netcinez";

#[derive(Default)]
pub struct Netcinez;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("movie"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h2", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = if href.contains("/tvshows/") {
                "TvSeries".into()
            } else {
                detect_tv_type(&title, &href, default_type)
            };
            let year = extract_year(&title);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                year,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Netcinez {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "pt-br".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Últimas Atualizações".into(),
                    data: "category/ultimos-filmes".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Filmes".into(),
                    data: "category/filmes".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Séries".into(),
                    data: "tvshows".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Ação".into(),
                    data: "category/acao".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Comédia".into(),
                    data: "category/comedia".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Drama".into(),
                    data: "category/drama".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Terror".into(),
                    data: "category/terror".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "category/ultimos-filmes"
        } else {
            req.data.trim_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{data}")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}/")
        };
        let default_type = if data.contains("tvshows") || data.contains("series") {
            "TvSeries"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Últimas Atualizações".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.dataplus h1", None)
            .or_else(|| select_first(&html, "div.dataplus span.original", None))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "div.headingder > div.cover", Some("data-bg"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");
        let year = select_first(&html, "#dato-1 > div:nth-child(5)", None)
            .and_then(|y| y.trim().parse::<i32>().ok());

        let mut episodes = Vec::new();
        for (idx, li) in extract_blocks(&html, "li", Some("datix")).into_iter().enumerate() {
            let Some(ep_href) = select_first(li, "a", Some("href")) else { continue };
            let ep_name = select_first(li, "a > span.datix", None);
            let datex = select_first(li, "a > span.datex", None).unwrap_or_default();
            let season = datex.split('-').next().and_then(|s| s.trim().parse::<u32>().ok()).or(Some(1));
            let ep_num = datex.split('-').nth(1).and_then(|s| s.trim().parse::<u32>().ok()).or(Some((idx + 1) as u32));
            episodes.push(Episode {
                data: fix_url(MAIN_URL, &ep_href),
                name: ep_name,
                season,
                episode: ep_num,
                ..Default::default()
            });
        }
        let tv_type = if episodes.is_empty() { "Movie" } else { "TvSeries" };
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
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let Some(iframe_url) = select_first(&html, "#player-container iframe", Some("src")) else {
            return Ok(vec![]);
        };
        let iframe_html = host::http_get(&fix_url(MAIN_URL, &iframe_url))?;
        let mut links = Vec::new();
        for a_html in extract_blocks(&iframe_html, "a", None) {
            let Some(inter) = select_first(a_html, ".", Some("href")) else { continue };
            let label = select_first(a_html, ".", None).unwrap_or_else(|| NAME.into());
            if let Ok(final_html) = host::http_get(&fix_url(MAIN_URL, &inter)) {
                if let Some(final_url) = select_first(&final_html, "div.container a", Some("href"))
                    .or_else(|| select_first(&final_html, "source", Some("src")))
                {
                    let is_m3u8 = final_url.contains(".m3u8");
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: label,
                        url: final_url,
                        referer: MAIN_URL.into(),
                        quality: 720,
                        is_m3u8,
                        ..Default::default()
                    });
                }
            }
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Netcinez);
