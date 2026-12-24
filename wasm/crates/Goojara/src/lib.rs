use phisher_common::*;
use ruststream_sdk::*;
use std::collections::HashMap;

const MAIN_URL: &str = "https://ww1.goojara.to";
const NAME: &str = "Goojara";

#[derive(Default)]
pub struct Goojara;

fn default_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Referer".into(), format!("{MAIN_URL}/"));
    h.insert(
        "User-Agent".into(),
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0".into(),
    );
    h
}

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    let mut out = Vec::new();
    let container = select_first(html, "#xbrd > div:nth-child(4)", None);
    let _ = container;
    for card in extract_blocks(html, "a", None) {
        let Some(title) = select_first(card, "span.mtl", None) else {
            continue;
        };
        let Some(href) = select_first(card, "a", Some("href")) else {
            continue;
        };
        let full_href = fix_url(MAIN_URL, &href);
        let poster = select_first(card, "img", Some("data-src"))
            .or_else(|| select_first(card, "img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let tv_type = detect_tv_type(&title, &full_href, default_type);
        out.push(SearchResponse {
            name: title,
            url: full_href,
            api_name: NAME.into(),
            tv_type,
            poster_url: poster,
            ..Default::default()
        });
    }
    out
}

impl Provider for Goojara {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Recently Updated Movies".into(),
                    data: "watch-movies-recent".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular Movies".into(),
                    data: "watch-movies-popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Recently Updated Series".into(),
                    data: "watch-series-recent".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular Series".into(),
                    data: "watch-series-popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "watch-anime".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() {
            "watch-movies-recent"
        } else {
            req.data.trim_start_matches('/')
        };
        let url = format!("{MAIN_URL}/{path}?p={page}");
        let default_type = if path.contains("series") {
            "TvSeries"
        } else if path.contains("anime") {
            "Anime"
        } else {
            "Movie"
        };
        let html = host::http_request("GET", &url, Some(default_headers()), None)?;
        let list = parse_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Recently Updated Movies".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let mut h = default_headers();
        h.insert(
            "Content-Type".into(),
            "application/x-www-form-urlencoded".into(),
        );
        let body = format!("z=Mwxxa3Vnaw&x=b3716e05ff&q={}", url_encode(query));
        let html = host::http_request("POST", &format!("{MAIN_URL}/xmre.php"), Some(h), Some(&body))?;
        let mut out = Vec::new();
        for block in extract_blocks(&html, "li", None) {
            let Some(href) = select_first(block, "a", Some("href")) else {
                continue;
            };
            let full_href = fix_url(MAIN_URL, &href);
            let title = select_first(block, "a", None).unwrap_or_else(|| "Untitled".into());
            let tv_type = detect_tv_type(&title, &full_href, "Movie");
            out.push(SearchResponse {
                name: title,
                url: full_href,
                api_name: NAME.into(),
                tv_type,
                ..Default::default()
            });
        }
        Ok(out)
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_request("GET", url, Some(default_headers()), None)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, "img.im", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.fset p", None)
            .or_else(|| og_meta(&html, "og:description"));
        let year = extract_year(&title).or_else(|| plot.as_deref().and_then(extract_year));

        let mut episodes = Vec::new();
        for (idx, href) in select_all(&html, "div.seho a, #ep a", Some("href"))
            .into_iter()
            .enumerate()
        {
            let ep_url = fix_url(MAIN_URL, &href);
            if !ep_url.is_empty() {
                let (s, e) = parse_season_episode(&ep_url);
                let s_num = s.unwrap_or(1);
                let e_num = e.unwrap_or((idx + 1) as u32);
                episodes.push(Episode {
                    data: ep_url,
                    name: Some(format!("S{s_num:02}E{e_num:02}")),
                    season: Some(s_num),
                    episode: Some(e_num),
                    ..Default::default()
                });
            }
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
            detect_tv_type(&title, url, "TvSeries")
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
        let html = host::http_request("GET", data, Some(default_headers()), None)?;
        let mut links = Vec::new();
        for href in select_all(&html, "#drl a, iframe", Some("href"))
            .into_iter()
            .chain(select_all(&html, "iframe", Some("src")))
        {
            let full = fix_url(MAIN_URL, &href);
            if full.starts_with("http") {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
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

export_provider!(Goojara);
