use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://comix.to";
const NAME: &str = "Comix";

#[derive(Default)]
pub struct Comix;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    let mut blocks = extract_blocks(html, "div", Some("class=\"lrow"));
    if blocks.is_empty() {
        blocks = extract_blocks(html, "article", None);
    }
    blocks
        .into_iter()
        .filter_map(|card| {
            let href = select_first(card, "a.lrow__title-link, a.lrow__poster, a[href*='/title/']", Some("href"))
                .or_else(|| select_first(card, "a", Some("href")))?;
            let title = select_first(card, ".lrow__title, .card__title, h3, h2, h4, .title, .comic-title", None)
                .or_else(|| select_first(card, "a.lrow__title-link", None))?;
            let poster = select_first(card, "a.lrow__poster img, .poster img, img", Some("data-src"))
                .or_else(|| select_first(card, "a.lrow__poster img, .poster img, img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            Some(SearchResponse {
                name: title,
                url: fix_url(MAIN_URL, &href),
                api_name: NAME.into(),
                tv_type: "Manga".into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for Comix {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Manga".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Trending Today".into(), data: "trending".into(), horizontal_images: false },
                MainPageRequest { name: "Recently Updated".into(), data: "latest".into(), horizontal_images: false },
                MainPageRequest { name: "Most Popular".into(), data: "popular".into(), horizontal_images: false },
                MainPageRequest { name: "New Releases".into(), data: "new".into(), horizontal_images: false },
                MainPageRequest { name: "Top Rated".into(), data: "rating".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let key = if req.data.is_empty() { "trending" } else { req.data.as_str() };
        let url = format!("{MAIN_URL}/browser?order={key}&page={page}");
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Trending Today".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/browser?keyword={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None)
            .or_else(|| og_meta(&html, "og:title"))
            .unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image").map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");

        let mut episodes = Vec::new();
        for (idx, href) in select_all(&html, "a[href*='-chapter-']", Some("href"))
            .into_iter()
            .enumerate()
        {
            let full = fix_url(MAIN_URL, &href);
            let num = full
                .split("-chapter-")
                .nth(1)
                .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or((idx + 1) as u32);
            episodes.push(Episode {
                data: full,
                name: Some(format!("Chapter {num}")),
                season: Some(1),
                episode: Some(num),
                ..Default::default()
            });
        }
        sort_and_dedup_episodes(&mut episodes);

        Ok(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Manga".into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, _data: &str) -> Result<Vec<ExtractorLink>, String> {
        // Comix is a comic/manga reader; chapters contain image pages rather than video streams.
        Ok(vec![])
    }
}

export_provider!(Comix);
