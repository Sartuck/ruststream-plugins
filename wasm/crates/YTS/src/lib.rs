use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://yts.bz";
const NAME: &str = "YTS";

#[derive(Default)]
pub struct Yts;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("browse-movie-wrap"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "div.browse-movie-bottom a", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
            let year = select_first(card, "a div.browse-movie-year", None)
                .and_then(|y| y.trim().parse::<i32>().ok());
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "Movie".into(),
                poster_url: poster,
                year,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Yts {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Movie".into(), "Torrent".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest".into(),
                    data: "browse-movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "4K Movies".into(),
                    data: "browse-movies/0/2160p/all/0/latest/0/all".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "1080p Movies".into(),
                    data: "browse-movies/0/1080p/all/0/latest/0/all".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Rated".into(),
                    data: "browse-movies/0/all/all/0/rating/0/all".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Trending".into(),
                    data: "browse-movies/0/all/all/0/seeds/0/all".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "browse-movies"
        } else {
            req.data.trim_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{data}")
        } else {
            format!("{MAIN_URL}/{data}?page={page}")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        // `?page=1` sends the site back to its unfiltered list.
        let more = if page > 1 { format!("?page={page}") } else { String::new() };
        let url = format!("{MAIN_URL}/browse-movies/{q}/all/all/0/latest/0/all{more}");
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "#mobile-movie-info h1", None).unwrap_or_else(|| "Movie".into());
        let poster = select_first(&html, "#movie-poster img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "#synopsis p", None);
        let year = select_first(&html, "#mobile-movie-info h2", None)
            .and_then(|y| y.trim().parse::<i32>().ok());

        Ok(with_details(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
            plot,
            poster_url: poster,
            year,
            episodes: vec![Episode {
                data: url.into(),
                name: Some(title),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for a in extract_blocks(&html, "a", Some("magnet-download")) {
            let Some(href) = select_first(a, ".", Some("href")) else { continue };
            let title = select_first(a, ".", Some("title")).unwrap_or_else(|| "Magnet".into());
            let quality = if title.contains("2160") {
                2160
            } else if title.contains("1080") {
                1080
            } else {
                720
            };
            links.push(ExtractorLink {
                source: NAME.into(),
                name: title,
                url: href,
                referer: String::new(),
                quality,
                is_m3u8: false,
                ..Default::default()
            });
        }
        Ok(links)
    }
}

export_provider!(Yts);
