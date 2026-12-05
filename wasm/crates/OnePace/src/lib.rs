use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://onepace.co";
const NAME: &str = "OnePace";

#[derive(Default)]
pub struct OnePace;

impl Provider for OnePace {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into()],
            has_main_page: true,
        }
    }

    fn get_main_page(&self, _page: u32, _req: MainPageRequest) -> Result<HomePageResponse, String> {
        let url = format!("{MAIN_URL}/watch/");
        let html = host::http_get(&url)?;
        let mut list = Vec::new();
        for a in extract_blocks(&html, "a", Some("href=")) {
            let Some(href) = select_first(a, ".", Some("href")) else { continue };
            if !href.contains("/watch/") && !href.contains("/series/") { continue; }
            let title = select_first(a, ".", None).unwrap_or_else(|| "One Pace".into());
            let poster = select_first(a, "img", Some("data-src"))
                .or_else(|| select_first(a, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            list.push(SearchResponse {
                name: title,
                url: fix_url(MAIN_URL, &href),
                api_name: NAME.into(),
                tv_type: "Anime".into(),
                poster_url: poster,
                ..Default::default()
            });
        }
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: "One Pace Arcs".into(),
                list,
                is_horizontal_images: false,
            }],
            has_next: false,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = query.to_ascii_lowercase();
        let home = self.get_main_page(1, MainPageRequest::default())?;
        Ok(home.items.into_iter().flat_map(|l| l.list).filter(|i| i.name.to_ascii_lowercase().contains(&q)).collect())
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1", None).unwrap_or_else(|| "One Pace".into());
        let plot = select_first(&html, "meta[name=description]", Some("content"));
        let slug = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let eps_json = host::http_get(&format!("{MAIN_URL}/wp-json/dgt/v1/episodes?series={slug}")).unwrap_or_default();
        let mut episodes = Vec::new();
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&eps_json) {
            for (idx, ep) in arr.iter().enumerate() {
                let ep_url = ep.get("url").or_else(|| ep.get("link")).and_then(|v| v.as_str()).unwrap_or(url);
                let ep_name = ep.get("title").and_then(|v| v.as_str()).map(str::to_string);
                episodes.push(Episode {
                    data: fix_url(MAIN_URL, ep_url),
                    name: ep_name,
                    season: Some(1),
                    episode: Some((idx + 1) as u32),
                    ..Default::default()
                });
            }
        }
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
            tv_type: "Anime".into(),
            plot,
            episodes,
            ..Default::default()
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for src in select_all(&html, "iframe[src]", Some("src"))
            .into_iter()
            .chain(select_all(&html, "iframe[data-litespeed-src]", Some("data-litespeed-src")))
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

export_provider!(OnePace);
