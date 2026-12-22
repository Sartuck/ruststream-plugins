use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://www.topcartoons.tv";
const NAME: &str = "Topcartoons";

#[derive(Default)]
pub struct Topcartoons;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "a > img", Some("alt"))?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "a img", Some("data-src"))
                .or_else(|| select_first(card, "a img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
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

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/?s={q}")
        } else {
            format!("{MAIN_URL}/page/{page}/?s={q}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.header-content h1", None).unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "a.blog-img img", Some("data-src"))
            .or_else(|| select_first(&html, "a.blog-img img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.entry-content", None);

        let mut episodes = Vec::new();
        for (idx, ep_html) in extract_blocks(&html, "article", None).into_iter().enumerate() {
            let Some(href) = select_first(ep_html, "a", Some("href")) else { continue };
            let Some(ep_name) = select_first(ep_html, "h3 a", None) else { continue };
            let full = fix_url(MAIN_URL, &href);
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
        let tv_type = if episodes.is_empty() { "Movie" } else { "Cartoon" };
        if episodes.is_empty() {
            episodes.push(Episode {
                data: url.into(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        }

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let Some(video_url) = og_meta(&html, "og:video:url") else {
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
