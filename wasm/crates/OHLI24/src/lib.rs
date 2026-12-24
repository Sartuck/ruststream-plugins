use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://ani.ohli24.com";
const NAME: &str = "OHLI24";

#[derive(Default)]
pub struct Ohli24;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("list-row"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "div.post-title", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "div.list-desc a", Some("href"))?);
            let poster = select_first(card, "img", Some("src")).map(|p| fix_url(MAIN_URL, &p));
            let tv_type = if href.contains("bo_table=movie") || title.contains("극장판") {
                "AnimeMovie".into()
            } else {
                default_type.into()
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

impl Provider for Ohli24 {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "ko".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "AsianDrama".into(), "TvSeries".into(), "Movie".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "방영중 (Airing)".into(),
                    data: "bbs/board.php?bo_table=ing".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "완결 (Completed)".into(),
                    data: "bbs/board.php?bo_table=end".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "극장판 (Movies)".into(),
                    data: "bbs/board.php?bo_table=movie".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "특집 / OVA".into(),
                    data: "bbs/board.php?bo_table=ova".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "bbs/board.php?bo_table=ing"
        } else {
            req.data.trim_start_matches('/')
        };
        let sep = if data.contains('?') { "&" } else { "?" };
        let url = format!("{MAIN_URL}/{data}{sep}page={page}");
        let default_type = if data.contains("bo_table=movie") {
            "AnimeMovie"
        } else {
            "Anime"
        };
        let html = host::http_get(&url)?;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "방영중".into() } else { req.name },
                list: parse_cards(&html, default_type),
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/bbs/search.php?srows=24&gr_id=&sfl=wr_subject&stx={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "div.view-title h1", None).unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "div.image img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.view-stocon, div.view-cont", None);

        let mut episodes = Vec::new();
        for (idx, li) in extract_blocks(&html, "li", Some("list-item")).into_iter().enumerate() {
            let Some(href) = select_first(li, "a", Some("href")) else { continue };
            let full = fix_url(MAIN_URL, &href);
            let ep_name = select_first(li, "a", None);
            let (s, e) = parse_season_episode(&format!("{} {full}", ep_name.as_deref().unwrap_or("")));
            episodes.push(Episode {
                data: full,
                name: ep_name,
                season: Some(s.unwrap_or(1)),
                episode: Some(e.unwrap_or((idx + 1) as u32)),
                ..Default::default()
            });
        }
        let tv_type = if episodes.len() <= 1 && (url.contains("bo_table=movie") || title.contains("극장판")) {
            "AnimeMovie"
        } else {
            "Anime"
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
        for src in select_all(&html, "iframe", Some("src"))
            .into_iter()
            .chain(select_all(&html, "form.tt input[name=vurl]", Some("value")))
        {
            let u = fix_url(MAIN_URL, &src);
            if u.is_empty() { continue; }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Stream".into(),
                url: u.clone(),
                referer: format!("{MAIN_URL}/"),
                quality: 1080,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Ohli24);
