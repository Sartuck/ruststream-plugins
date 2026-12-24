use std::collections::HashMap;
use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://pencurimoviesubmalay26.site";
const NAME: &str = "PMSM";

#[derive(Default)]
pub struct Pmsm;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let mut results = Vec::new();
    for card in extract_blocks(html, "div", Some("item-box")) {
        let Some(href) = select_first(card, "a", Some("href")) else {
            continue;
        };
        let raw_title = select_first(card, "h3", None).unwrap_or_default();
        let title = raw_title
            .rsplit_once('(')
            .map(|(t, _)| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or(raw_title);
        if title.is_empty() {
            continue;
        }
        let poster = select_first(card, "img", Some("data-src"))
            .or_else(|| select_first(card, "img", Some("data-original")))
            .or_else(|| select_first(card, "img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let full_url = fix_url(MAIN_URL, &href);
        let tv_type = if full_url.contains("/tvshows/") || full_url.contains("/series/") {
            "TvSeries".into()
        } else {
            detect_tv_type(&title, &full_url, default_type)
        };
        results.push(SearchResponse {
            name: title,
            url: full_url,
            api_name: NAME.into(),
            tv_type,
            poster_url: poster,
            ..Default::default()
        });
    }
    results
}

impl Provider for Pmsm {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "id".into(),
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
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "trending"
        } else {
            req.data.trim_matches('/')
        };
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
        let url = format!("{MAIN_URL}/?s={}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.details-title h3", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| NAME.into());
        let poster = select_first(&html, "div.content-poster img", Some("data-src"))
            .or_else(|| select_first(&html, "div.content-poster img", Some("src")))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.details-desc p", None);

        let mut episodes = Vec::new();
        for (idx, ep_html) in extract_blocks(&html, "li", None).into_iter().enumerate() {
            let Some(href) = select_first(ep_html, "a[href]", Some("href")) else {
                continue;
            };
            if select_first(ep_html, "span.ep-num", None).is_none()
                && select_first(ep_html, "span.ep-title", None).is_none()
            {
                continue;
            }
            let ep_num = select_first(ep_html, "span.ep-num", None)
                .and_then(|s| parse_episode_number(&s).or_else(|| s.parse::<u32>().ok()))
                .unwrap_or((idx + 1) as u32);
            let ep_title = select_first(ep_html, "span.ep-title", None);
            let full_ep = fix_url(MAIN_URL, &href);
            let s_num = ep_title
                .as_deref()
                .and_then(parse_season_number)
                .or_else(|| parse_season_number(&full_ep))
                .unwrap_or(1);
            episodes.push(Episode {
                data: full_ep,
                name: ep_title,
                season: Some(s_num),
                episode: Some(ep_num),
                ..Default::default()
            });
        }

        let tv_type = if !episodes.is_empty() || url.contains("/tvshows/") || url.contains("/series/") {
            "TvSeries"
        } else {
            "Movie"
        };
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
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        let mut idx = 0usize;

        for li in extract_blocks(&html, "li", Some("data-post")) {
            let nume = select_first(li, "li", Some("data-nume")).unwrap_or_default();
            if nume.is_empty() || nume.eq_ignore_ascii_case("fake") {
                continue;
            }
            let Some(post) = select_first(li, "li", Some("data-post")) else {
                continue;
            };
            let ptype = select_first(li, "li", Some("data-type")).unwrap_or_else(|| "movie".into());

            let mut headers = HashMap::new();
            headers.insert("X-Requested-With".into(), "XMLHttpRequest".into());
            headers.insert(
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            );
            let body = format!(
                "action=zeta_player_ajax&post={}&nume={}&type={}",
                url_encode(&post),
                url_encode(&nume),
                url_encode(&ptype)
            );
            let ajax_url = format!("{MAIN_URL}/wp-admin/admin-ajax.php");
            let Ok(resp) = host::http_request("POST", &ajax_url, Some(headers), Some(&body)) else {
                continue;
            };
            let val: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            let embed = val
                .get("embed_url")
                .and_then(|v| v.as_str())
                .map(|v| select_first(v, "iframe", Some("src")).unwrap_or_else(|| v.to_string()))
                .or_else(|| select_first(&resp, "iframe", Some("src")));
            if let Some(raw_url) = embed {
                let full = fix_url(MAIN_URL, &raw_url);
                if full.is_empty() {
                    continue;
                }
                idx += 1;
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: format!("Server {idx}"),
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

export_provider!(Pmsm);
