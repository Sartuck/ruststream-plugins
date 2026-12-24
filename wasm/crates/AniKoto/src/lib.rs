use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://anikototv.bz";
const NAME: &str = "AniKoto";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/149.0.0.0 Safari/537.36";

#[derive(Default)]
pub struct AniKoto;

fn ajax_headers(referer: &str) -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("User-Agent".into(), UA.into());
    h.insert("X-Requested-With".into(), "XMLHttpRequest".into());
    h.insert(
        "Accept".into(),
        "application/json, text/javascript, */*; q=0.01".into(),
    );
    h.insert("Referer".into(), referer.into());
    h
}

fn ajax_get_json(url: &str, referer: &str) -> Result<Value, String> {
    let body = host::http_request("GET", url, Some(ajax_headers(referer)), None)?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn parse_cards(html: &str) -> Vec<SearchResponse> {
    extract_blocks(html, "div", Some("class=\"item"))
        .into_iter()
        .filter_map(|card| {
            let title = select_first(card, "a.name.d-title", None)
                .or_else(|| select_first(card, "a[title]", Some("title")))
                .or_else(|| select_first(card, "a[href*='/watch/']", None))?;
            let href = select_first(card, "a.name.d-title", Some("href"))
                .or_else(|| select_first(card, "div.poster a", Some("href")))
                .or_else(|| select_first(card, "a", Some("href")))?;
            let poster = select_first(card, "div.poster img", Some("data-src"))
                .or_else(|| select_first(card, "div.poster img", Some("src")))
                .or_else(|| select_first(card, "img", Some("data-src")))
                .or_else(|| select_first(card, "img", Some("src")))
                .map(|p| fix_url(MAIN_URL, &p));
            let type_text = select_first(card, ".type, .right", None)
                .unwrap_or_default()
                .to_ascii_lowercase();
            let tv_type = if type_text.contains("movie") {
                "AnimeMovie"
            } else if type_text.contains("ova") {
                "OVA"
            } else {
                "Anime"
            };
            Some(SearchResponse {
                name: title,
                url: fix_url(MAIN_URL, &href),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

fn decode_hash_m3u8(url: &str) -> Option<String> {
    let (_, after_hash) = url.split_once('#')?;
    let encoded = after_hash.split('#').next()?.trim();
    if encoded.is_empty() {
        return None;
    }
    let decoded = host::base64_decode(encoded).ok()?;
    let proxied = decoded.replace(
        "vibeplayer.site",
        "nanobyte.bigdreamsmalldi.workers.dev",
    );
    if proxied.starts_with("http") && proxied.contains(".m3u8") {
        Some(proxied)
    } else {
        None
    }
}

impl Provider for AniKoto {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Latest Updated".into(),
                    data: "filter?keyword=&type=&status%5B%5D=currently-airing&ep_min=&ep_max=&sort=latest-updated".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Airing".into(),
                    data: "filter?keyword=&type=&status%5B%5D=currently-airing&ep_min=&ep_max=&sort=top-airing".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Most Popular".into(),
                    data: "filter?keyword=&type=&sort=most-popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "filter?keyword=&type%5B%5D=movie&sort=latest-updated".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "OVA".into(),
                    data: "filter?keyword=&type%5B%5D=ova&sort=latest-updated".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let base = if req.data.is_empty() {
            format!("{MAIN_URL}/filter?keyword=&type=&status%5B%5D=currently-airing&ep_min=&ep_max=&sort=latest-updated")
        } else {
            fix_url(MAIN_URL, &req.data)
        };
        let sep = if base.contains('?') { '&' } else { '?' };
        let url = format!("{base}{sep}page={page}");
        let html = host::http_get(&url)?;
        let list = parse_cards(&html);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Latest Updated".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next: true,
        })
    }

    fn search(&self, query: &str, page: u32) -> Result<Vec<SearchResponse>, String> {
        let q = url_encode(query);
        let url = if page <= 1 {
            format!("{MAIN_URL}/filter?keyword={q}")
        } else {
            format!("{MAIN_URL}/filter?keyword={q}&page={page}")
        };
        let html = host::http_get(&url)?;
        Ok(parse_cards(&html))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let html = host::http_get(url)?;
        let title = select_first(&html, "#w-info h1.title, h1[itemprop=name], .title[itemprop=name]", None)
            .or_else(|| select_first(&html, "h1.title", None))
            .unwrap_or_else(|| "Untitled".into());
        let poster = select_first(&html, "#w-info .poster img, img[itemprop=image], .poster img", Some("data-src"))
            .or_else(|| select_first(&html, "#w-info .poster img, img[itemprop=image], .poster img", Some("src")))
            .map(|p| fix_url(MAIN_URL, &p));
        let plot = select_first(
            &html,
            "#w-info .synopsis .content, #w-info .synopsis, .synopsis .content",
            None,
        );
        let is_movie = select_first(&html, "#w-info a[href*='/type/movie']", Some("href")).is_some();
        let is_ova = select_first(&html, "#w-info a[href*='/type/ova']", Some("href")).is_some();

        let anime_id = select_first(&html, "#watch-main", Some("data-id"))
            .or_else(|| select_first(&html, "[data-id]", Some("data-id")))
            .unwrap_or_default();

        let mut episodes = Vec::new();
        let mut dubbed = Vec::new();
        if !anime_id.is_empty() {
            let ep_url = format!("{MAIN_URL}/ajax/episode/list/{anime_id}");
            if let Ok(json) = ajax_get_json(&ep_url, url) {
                if let Some(ep_html) = json.get("result").and_then(|v| v.as_str()) {
                    for (idx, block) in extract_blocks(ep_html, "a", Some("data-ids"))
                        .into_iter()
                        .enumerate()
                    {
                        let Some(server_ids) = select_first(block, "a", Some("data-ids")) else {
                            continue;
                        };
                        let ep_num = select_first(block, "a", Some("data-num"))
                            .and_then(|s| s.parse::<u32>().ok())
                            .unwrap_or((idx + 1) as u32);
                        let ep_name = select_first(block, ".d-title", None)
                            .or_else(|| select_first(block, "a", Some("title")));
                        let data = format!("{MAIN_URL}/ajax/server/list?servers={server_ids}|{url}");
                        if select_first(block, "a", Some("data-dub")).as_deref() == Some("1") {
                            dubbed.push(data.clone());
                        }
                        episodes.push(Episode {
                            data,
                            name: ep_name,
                            season: Some(1),
                            episode: Some(ep_num),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        add_dubs(&mut episodes, |e| dubbed.contains(&e.data).then(|| format!("{}|dub", e.data)));

        let tv_type = if is_movie {
            "AnimeMovie"
        } else if is_ova {
            "OVA"
        } else {
            "Anime"
        };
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
        let (data, only) = match data.strip_suffix("|dub") {
            Some(data) => (data, ".type[data-type=dub] [data-link-id]"),
            None => (data, ".type:not([data-type=dub]) [data-link-id]"),
        };
        let (server_list_url, referer) = data.split_once('|').unwrap_or((data, MAIN_URL));
        let json = ajax_get_json(server_list_url, referer)?;
        let Some(server_html) = json.get("result").and_then(|v| v.as_str()) else {
            return Ok(vec![]);
        };

        let mut link_ids = select_all(server_html, only, Some("data-link-id"));
        if link_ids.is_empty() {
            link_ids = select_all(server_html, "[data-link-id]", Some("data-link-id"));
        }
        let mut links = Vec::new();
        for link_id in link_ids {
            if link_id.trim().is_empty() {
                continue;
            }
            let get_url = format!("{MAIN_URL}/ajax/server?get={}", url_encode(&link_id));
            let Ok(srv_json) = ajax_get_json(&get_url, referer) else {
                continue;
            };
            let Some(raw_embed) = srv_json
                .get("result")
                .and_then(|r| r.get("url"))
                .and_then(|u| u.as_str())
            else {
                continue;
            };
            let embed_url = fix_url(MAIN_URL, raw_embed);
            if let Some(m3u8) = decode_hash_m3u8(&embed_url) {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: host_label(&embed_url),
                    url: m3u8,
                    referer: embed_url,
                    quality: 1080,
                    is_m3u8: true,
                    ..Default::default()
                });
            } else if embed_url.contains(".m3u8") || embed_url.contains(".mp4") {
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: NAME.into(),
                    url: embed_url.clone(),
                    referer: format!("{MAIN_URL}/"),
                    quality: 1080,
                    is_m3u8: embed_url.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(label_links(links))
    }
}

export_provider!(AniKoto);
