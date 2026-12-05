use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://banglaplex.click";
const NAME: &str = "BanglaPlex";

#[derive(Default)]
pub struct BanglaPlex;

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("col-md-2"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "div.movie-img > div.movie-title > h3 > a", None)?;
            let href = fix_url(
                MAIN_URL,
                &select_first(card, "div.movie-img > div.movie-title > h3 > a", Some("href"))?,
            );
            let style = select_first(card, "div > div.latest-movie-img-container", Some("style"));
            let poster = style
                .as_deref()
                .and_then(|s| between(s, "url('", "')"))
                .map(|p| fix_url(MAIN_URL, p));
            let quality = select_first(card, "span.label.label-primary", None);
            Some(SearchResponse {
                name: title,
                url: href,
                api_name: NAME.into(),
                tv_type: "Movie".into(),
                poster_url: poster,
                quality,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for BanglaPlex {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "bn".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() { "#hot" } else { req.data.as_str() };
        let url = if data == "#hot" {
            MAIN_URL.to_string()
        } else if page <= 1 {
            format!("{MAIN_URL}/{}.html", data.trim_start_matches('/'))
        } else {
            format!("{MAIN_URL}/{}/{page}.html", data.trim_start_matches('/'))
        };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() { "Trending".into() } else { req.name },
                list,
                is_horizontal_images: false,
            }],
            has_next: data != "#hot",
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/search?q={q}")
        } else {
            format!("{MAIN_URL}/search?q={q}&per_page={}", page * 12)
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let raw_title = og_meta(&html, "og:title").unwrap_or_else(|| "Untitled".into());
        let title = raw_title
            .split(" | Watch Online")
            .next()
            .unwrap_or(&raw_title)
            .trim()
            .to_string();
        let poster = select_first(&html, "#info > div > div > img", Some("src"))
            .or_else(|| og_meta(&html, "og:image"))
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
        for src in select_all(&html, "div.video-embed-container > iframe", Some("src")) {
            let full = fix_url(MAIN_URL, &src);
            if !full.is_empty() {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Embed".into(),
                    url: full.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 720,
                    is_m3u8: full.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        for dl in select_all(&html, "#download a", Some("href")) {
            let full = fix_url(MAIN_URL, &dl);
            if !full.is_empty() && !full.starts_with('#') {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: "Download".into(),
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

export_provider!(BanglaPlex);
