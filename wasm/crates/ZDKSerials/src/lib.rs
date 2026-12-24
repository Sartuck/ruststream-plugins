use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://zdkserials.site";
const NAME: &str = "ZDKSerials";

#[derive(Default)]
pub struct ZdkSerials;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", Some("zdk-card"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, ".zdk-ttl", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, ".", Some("href"))?);
            let poster = select_first(card, "img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "TvSeries".into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for ZdkSerials {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["TvSeries".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest Episodes".into(),
                    data: "hindi/latest-episodes".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Star Plus".into(),
                    data: "hindi/star-plus".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Colors TV".into(),
                    data: "hindi/colors-tv".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Zee TV".into(),
                    data: "hindi/zee-tv".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Sony TV".into(),
                    data: "hindi/sony-tv".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "SAB TV".into(),
                    data: "hindi/sab-tv".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "hindi/latest-episodes"
        } else {
            req.data.trim_matches('/')
        };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{data}/")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}/")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Latest Episodes".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None).unwrap_or_else(|| "Show".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let mut episodes = Vec::new();
        for (idx, ep) in extract_blocks(&html, "a", Some("zdk-ep")).into_iter().enumerate() {
            let Some(href) = select_first(ep, ".", Some("href")) else { continue };
            let ep_name = select_first(ep, ".zdk-ep-info .n", None);
            let full = fix_url(MAIN_URL, &href);
            let (s, e) = parse_season_episode(&format!("{} {full}", ep_name.as_deref().unwrap_or("")));
            episodes.push(Episode {
                data: full,
                name: ep_name,
                season: Some(s.unwrap_or(1)),
                episode: Some(e.unwrap_or((idx + 1) as u32)),
                ..Default::default()
            });
        }
        sort_and_dedup_episodes(&mut episodes);
        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "TvSeries".into(),
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let src = select_first(&html, "iframe#zdk-frame", Some("src"))
            .or_else(|| select_first(&html, ".zdk-player iframe", Some("src")));
        let Some(iframe_src) = src else {
            return Ok(vec![]);
        };
        let u = fix_url(MAIN_URL, &iframe_src);
        Ok(resolve_links_list(
            vec![ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url: u.clone(),
                referer: data.into(),
                quality: 720,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            }],
            MAIN_URL,
        ))
    }
}

export_provider!(ZdkSerials);
