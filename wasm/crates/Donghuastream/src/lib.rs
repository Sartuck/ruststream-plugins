use phisher_common::*;
use ruststream_sdk::*;

const MAIN_URL: &str = "https://donghuastream.org";
const NAME: &str = "Donghuastream";

#[derive(Default)]
pub struct Donghuastream;

fn parse_cards(html: &str, default_type: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "article", None)
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "div.bsx > a", Some("title"))
                .or_else(|| select_first(card, "div.bsx h2", None))?;
            let href = fix_url(MAIN_URL, &select_first(card, "div.bsx > a", Some("href"))?);
            let poster = select_first(card, "div.bsx a img", Some("data-src"))
                .or_else(|| select_first(card, "div.bsx a img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let typez = select_first(card, ".typez", None).unwrap_or_default().to_ascii_lowercase();
            let tv_type = if typez.contains("movie") {
                "AnimeMovie"
            } else {
                default_type
            };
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

fn parse_quality(label: &str) -> u32 {
    let lower = label.to_ascii_lowercase();
    if lower.contains("2160") || lower.contains("4k") {
        2160
    } else if lower.contains("1080") {
        1080
    } else if lower.contains("720") {
        720
    } else if lower.contains("480") {
        480
    } else if lower.contains("360") {
        360
    } else {
        1080
    }
}

impl Provider for Donghuastream {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "zh".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest { name: "Recently Updated".into(), data: "anime/?status=&type=&order=update".into(), horizontal_images: false },
                MainPageRequest { name: "Popular".into(), data: "anime/?status=&type=&order=popular".into(), horizontal_images: false },
                MainPageRequest { name: "Ongoing".into(), data: "anime/?status=ongoing&type=&order=update".into(), horizontal_images: false },
                MainPageRequest { name: "Completed".into(), data: "anime/?status=completed&type=&order=update".into(), horizontal_images: false },
                MainPageRequest { name: "Donghua Movies".into(), data: "anime/?status=&type=movie&order=update".into(), horizontal_images: false },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "anime/?status=&type=&order=update"
        } else {
            req.data.trim_start_matches('/')
        };
        let url = if data.ends_with("page=") {
            format!("{MAIN_URL}/{data}{page}")
        } else if data.contains('?') {
            format!("{MAIN_URL}/{data}&page={page}")
        } else if page <= 1 {
            format!("{MAIN_URL}/{}", data.trim_end_matches('/'))
        } else {
            format!("{MAIN_URL}/{}/page/{page}/", data.trim_end_matches('/'))
        };
        let default_type = if data.contains("type=movie") { "AnimeMovie" } else { "Anime" };
        let html = host::http_get(&url)?;
        let list = parse_cards(&html, default_type);
        let has_next = !list.is_empty();
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Recently Updated".into()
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
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/?s={q}")
        } else {
            format!("{MAIN_URL}/page/{page}/?s={q}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html, "Anime"))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "h1.entry-title", None)
            .unwrap_or_else(|| "Untitled".into());
        let first_ep_href = select_first(&html, ".eplister li > a", Some("href")).unwrap_or_default();
        let poster = select_first(&html, "div.ime > img", Some("data-src"))
            .or_else(|| select_first(&html, "div.ime > img", Some("src")))
            .or_else(|| og_meta(&html, "og:image"))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(&html, "div.entry-content", None);
        let spe_text = select_first(&html, ".spe", None).unwrap_or_default();
        let is_movie = spe_text.contains("Movie");

        if is_movie {
            let ep_url = if first_ep_href.is_empty() {
                url.to_string()
            } else {
                fix_url(MAIN_URL, &first_ep_href)
            };
            return Ok(with_details(LoadResponse {
                name: title.clone(),
                url: url.into(),
                api_name: NAME.into(),
                tv_type: "AnimeMovie".into(),
                plot,
                poster_url: poster,
                episodes: vec![Episode {
                    data: ep_url,
                    name: Some(title),
                    season: Some(1),
                    episode: Some(1),
                    ..Default::default()
                }],
                ..Default::default()
            }));
        }

        let mut episodes = Vec::new();
        if !first_ep_href.is_empty() {
            let ep_page_url = fix_url(MAIN_URL, &first_ep_href);
            if let Ok(ep_doc) = host::http_get(&ep_page_url) {
                for li in extract_blocks(&ep_doc, "li", None) {
                    if !li.contains("<a") {
                        continue;
                    }
                    let Some(href) = select_first(li, "a", Some("href")) else {
                        continue;
                    };
                    let span_text = select_first(li, "a span", None).unwrap_or_default();
                    let ep_str = span_text
                        .split_once('-')
                        .map(|(_, after)| after)
                        .unwrap_or(&span_text);
                    let ep_clean = ep_str
                        .rsplit_once('-')
                        .map(|(before, _)| before)
                        .unwrap_or(ep_str)
                        .trim();
                    let ep_num = ep_clean.parse::<u32>().ok();
                    let ep_name = if ep_clean.is_empty() {
                        None
                    } else {
                        Some(ep_clean.to_string())
                    };
                    episodes.push(Episode {
                        data: fix_url(MAIN_URL, &href),
                        name: ep_name,
                        season: Some(1),
                        episode: ep_num,
                        ..Default::default()
                    });
                }
            }
        }
        episodes.reverse();

        if episodes.is_empty() {
            // Finished shows can have an empty list; the first/latest buttons still work.
            for (idx, href) in select_all(&html, ".eplister li > a, .inepcx a", Some("href"))
                .into_iter()
                .filter(|href| href != "#")
                .enumerate()
            {
                let full = fix_url(MAIN_URL, &href);
                let ep_num = parse_episode_number(&full).unwrap_or((idx + 1) as u32);
                episodes.push(Episode {
                    data: full,
                    name: Some(format!("Episode {ep_num}")),
                    season: Some(1),
                    episode: Some(ep_num),
                    ..Default::default()
                });
            }
            episodes.reverse();
        }
        sort_and_dedup_episodes(&mut episodes);

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "Anime".into(),
            plot,
            poster_url: poster,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let html = host::http_get(data)?;
        let mut links = Vec::new();
        for opt in extract_blocks(&html, "option", Some("data-index")) {
            let Some(b64) = select_first(opt, "option", Some("value")) else {
                continue;
            };
            if b64.trim().is_empty() {
                continue;
            }
            let label = select_first(opt, "option", None).unwrap_or_else(|| NAME.into());
            let Ok(decoded) = host::base64_decode(&b64) else {
                continue;
            };
            let Some(raw_src) = select_first(&decoded, "iframe", Some("src")) else {
                continue;
            };
            let iframe_url = fix_url(MAIN_URL, &raw_src);
            if iframe_url.is_empty() {
                continue;
            }

            let final_url = if iframe_url.contains("vidmoly") {
                between(&iframe_url, "=\"", "\"")
                    .map(|s| format!("http:{s}"))
                    .unwrap_or(iframe_url)
            } else if iframe_url.contains("geo.dailymotion.com") {
                if let Some(vid) = between(&iframe_url, "video=", "&")
                    .or_else(|| iframe_url.split("video=").nth(1))
                {
                    if !vid.is_empty() {
                        format!("https://www.dailymotion.com/video/{vid}")
                    } else {
                        iframe_url
                    }
                } else {
                    iframe_url
                }
            } else {
                iframe_url
            };

            let is_m3u8 = final_url.contains(".m3u8");
            links.push(ExtractorLink {
                source: NAME.into(),
                name: label.clone(),
                url: final_url,
                referer: format!("{MAIN_URL}/"),
                quality: parse_quality(&label),
                is_m3u8,
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(Donghuastream);
