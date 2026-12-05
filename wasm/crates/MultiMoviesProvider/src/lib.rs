use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://multimovies.garden";
const NAME: &str = "MultiMovies";

#[derive(Default)]
pub struct MultiMoviesProvider;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, ".poster-caption a, .details .title a, .data h3 a, h3, h2", None)?;
            let href = fix_url(MAIN_URL, &select_first(card, "a", Some("href"))?);
            let poster = select_first(card, "img", Some("src"))
                .or_else(|| select_first(card, "img", Some("data-src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let tv_type = if href.contains("/series/") || href.contains("/tvshows/") { "TvSeries" } else { "Movie" };
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for MultiMoviesProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let path = if req.data.is_empty() { "movies" } else { req.data.trim_start_matches('/') };
        let url = format!("{MAIN_URL}/{path}/page/{page}/");
        let html = host::http_get(&url)?;
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Movies".into() } else { req.name },
                list: parse_cards(&html),
                is_horizontal_images: false,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/search?q={}&page={page}", url_encode(query));
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.cinejoy-detail-title, h1", None).unwrap_or_else(|| "Untitled".into());
        let poster = og_meta(&html, "og:image")
            .or_else(|| select_first(&html, ".poster img, .watch-hero img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = og_meta(&html, "og:description");

        Ok(LoadResponse {
            name: title.clone(),
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Movie".into(),
            plot,
            poster_url: poster,
            episodes: vec![Episode {
                data: url.into(),
                name: Some(title),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for src in select_all(&html, "iframe", Some("src"))
            .into_iter()
            .chain(select_all(&html, "iframe", Some("data-src")))
        {
            let u = fix_url(MAIN_URL, &src);
            if u.is_empty() { continue; }
            links.push(ExtractorLink {
                source: NAME.into(),
                name: "Embed".into(),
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

export_provider!(MultiMoviesProvider);
