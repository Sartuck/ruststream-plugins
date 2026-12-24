use phisher_common::*;
use ruststream_sdk::*;
use std::collections::HashMap;

const MAIN_URL: &str = "https://megakino33.com";
const NAME: &str = "Megakino";

#[derive(Default)]
pub struct Megakino;

fn parse_main_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "a", Some("poster"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, ".", Some("href"))?);
            let poster = select_first(card, "img", Some("data-src"))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = detect_tv_type(&title, &href, default_type);
            let year = extract_year(&title);
            let quality = extract_quality(&title);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type,
                poster_url: poster,
                quality,
                year,
            })
        })
        .collect()
}

impl Provider for Megakino {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "de".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into(), "Cartoon".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Kinofilme".into(),
                    data: "kinofilme".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Serien".into(),
                    data: "serien".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Animation".into(),
                    data: "animation".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Dokumentationen".into(),
                    data: "dokumentation".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Action".into(),
                    data: "action".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Komödie".into(),
                    data: "komoedie".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Horror".into(),
                    data: "horror".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Thriller".into(),
                    data: "thriller".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() { "kinofilme" } else { req.data.trim_matches('/') };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{data}/")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}")
        };
        let default_type = if data.contains("serien") {
            "TvSeries"
        } else if data.contains("animation") {
            "Anime"
        } else {
            "Movie"
        };
        let html = host::http_get(&url)?;
        let list = parse_main_cards(&html, default_type);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Kinofilme".into() } else { req.name },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let mut headers = HashMap::new();
        headers.insert("Content-Type".into(), "application/x-www-form-urlencoded".into());
        let body = format!("do=search&subaction=search&story={}", url_encode(query));
        let html = host::http_request("POST", MAIN_URL, Some(headers), Some(&body))?;
        Ok(parse_main_cards(&html, "Movie"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.page__subcols.d-flex h1", None).unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "div.pmovie__poster.img-fit-cover img", Some("data-src"))
            .or_else(|| select_first(&html, "div.pmovie__poster.img-fit-cover img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.page__cols.d-flex p", None);
        let year = select_first(&html, "div.pmovie__year > span:nth-child(2)", None)
            .and_then(|y| y.trim().parse::<i32>().ok());

        let mut episodes = Vec::new();
        for (idx, opt) in extract_blocks(&html, "option", Some("data-season")).into_iter().enumerate() {
            let Some(val) = select_first(opt, ".", Some("value")) else { continue };
            let attr_ep = select_first(opt, ".", Some("data-season")).unwrap_or_default();
            let label = select_first(opt, ".", None).unwrap_or_default();
            let (s, e) = parse_season_episode(&format!("{label} {attr_ep}"));
            let ep_num = e
                .or_else(|| attr_ep.trim().parse::<u32>().ok())
                .unwrap_or((idx + 1) as u32);
            let s_num = s.unwrap_or(1);
            episodes.push(Episode {
                data: fix_url(MAIN_URL, &val),
                name: if label.is_empty() {
                    Some(format!("Episode {ep_num}"))
                } else {
                    Some(label)
                },
                season: Some(s_num),
                episode: Some(ep_num),
                ..Default::default()
            });
        }
        let mut tv_type = detect_tv_type(
            &title,
            url,
            if episodes.is_empty() { "Movie" } else { "TvSeries" },
        );
        if episodes.len() > 1 && tv_type == "Movie" {
            tv_type = "TvSeries".into();
        }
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
            tv_type,
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        if !data.contains(MAIN_URL) {
            return Ok(vec![ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url: data.into(),
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8: data.contains(".m3u8"),
                ..Default::default()
            }]);
        }
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for src in select_all(&html, "div.pmovie__player iframe", Some("src"))
            .into_iter()
            .chain(select_all(&html, "div.pmovie__player iframe", Some("data-src")))
        {
            let u = fix_url(MAIN_URL, &src);
            if u.is_empty() { continue; }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url: u.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Megakino);
