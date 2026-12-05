use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://www.topstreamfilm.live";
const NAME: &str = "Topstreamfilm";

#[derive(Default)]
pub struct Topstreamfilm;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "h3", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "a img", Some("data-src"))
                .or_else(|| select_first(card, "a img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let quality = select_first(card, "span.Qlty", None);
            let tv_type = if href.contains("/serie/") { "TvSeries" } else { "Movie" };
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                quality,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Topstreamfilm {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "de".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() { "filme-online-sehen" } else { req.data.as_str() };
        let url = if page <= 1 {
            format!("{MAIN_URL}/{data}/")
        } else {
            format!("{MAIN_URL}/{data}/page/{page}/")
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Movies/Series".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/?story={}&do=search&subaction=search", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.Title", None).unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "article div.TPostBg img.TPostBg", Some("data-src"))
            .or_else(|| select_first(&html, "article div.TPostBg img.TPostBg", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.Description p:nth-child(2)", None)
            .or_else(|| select_first(&html, "div.Description p", None));
        let year = select_first(&html, "span.Date.AAIco-date_range", None)
            .and_then(|y| y.trim().parse::<i32>().ok());

        let mut episodes = Vec::new();
        for (s_idx, s_block) in extract_blocks(&html, "div", Some("tt_season")).into_iter().enumerate() {
            for (e_idx, a_block) in extract_blocks(s_block, "a", Some("href=")).into_iter().enumerate() {
                let Some(href) = select_first(a_block, ".", Some("href")) else { continue };
                let ep_name = select_first(a_block, ".", None);
                episodes.push(Episode {
                    data: fix_url(MAIN_URL, &href),
                    name: ep_name,
                    season: Some((s_idx + 1) as u32),
                    episode: Some((e_idx + 1) as u32),
                    ..Default::default()
                });
            }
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
        }

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for src in select_all(&html, "div.TPlayer iframe", Some("src"))
            .into_iter()
            .chain(select_all(&html, "ul li", Some("data-link")))
        {
            let u = fix_url(MAIN_URL, &src);
            if u.is_empty() { continue; }
            let is_m3u8 = u.contains(".m3u8");
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
                url: u,
                referer: format!("{MAIN_URL}/"),
                quality: 720,
                is_m3u8,
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Topstreamfilm);
