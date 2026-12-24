use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://www.topcartoons.tv";
const NAME: &str = "Topcartoons";

#[derive(Default)]
pub struct Topcartoons;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", Some("class=\"card\""))
        .into_iter()
        .chain(extract_blocks(html, "a", Some("class=\"who\"")))
        .filter_map(|card| {
            let title = select_first(card, "span.t", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "Cartoon".into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Topcartoons {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Cartoon".into(), "TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Shows".into(),
                    data: "serie".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Latest".into(),
                    data: "".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Disney".into(),
                    data: "category/disney".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Cartoon Network".into(),
                    data: "category/cartoon-network".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Nickelodeon".into(),
                    data: "category/nickelodeon".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "serie"
        } else {
            req.data.trim_matches('/')
        };
        let url = if path.is_empty() {
            if page <= 1 {
                format!("{MAIN_URL}/")
            } else {
                format!("{MAIN_URL}/page/{page}/")
            }
        } else if page <= 1 {
            format!("{MAIN_URL}/{path}/")
        } else {
            format!("{MAIN_URL}/{path}/page/{page}/")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Shows".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    // shortcut: matches series names only, the site's own title search needs a browser.
    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        if page > 1 {
            return Ok(vec![]);
        }
        let html = host::http_get(&format!("{MAIN_URL}/serie/"))?;
        let query = query.trim().to_lowercase();
        Ok(parse_cards(&html).into_iter().filter(|c| c.name.to_lowercase().contains(&query)).collect())
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None).unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");

        let mut episodes = Vec::new();
        if url.contains("/serie/") {
            for (idx, card) in parse_cards(&html).into_iter().filter(|c| c.url.contains("/cartoons/")).enumerate() {
                episodes.push(Episode {
                    data: card.url,
                    name: Some(card.name),
                    season: Some(1),
                    episode: Some((idx + 1) as u32),
                    ..Default::default()
                });
            }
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
            tv_type: "Cartoon".into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let Some(video_url) = og_meta(&html, "og:video") else {
            return Ok(vec![]);
        };
        let is_m3u8 = video_url.contains(".m3u8");
        Ok(label_links(vec![ExtractorLink {
            source: NAME.into(),
            name: NAME.into(),
            url: video_url,
            referer: format!("{MAIN_URL}/"),
            quality: 720,
            is_m3u8,
            ..Default::default()
        }]))
    }
}

export_provider!(Topcartoons);
