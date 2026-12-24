use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://ani.pm";
const SETTLAR_REFERER: &str = "https://embed.settlar.io/embed/v1";
const NAME: &str = "AniPm";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Default)]
pub struct AniPm;

fn get_json(url: &str, referer: &str) -> Result<Value, String> {
    let mut h = HashMap::new();
    h.insert("User-Agent".into(), UA.into());
    h.insert("Referer".into(), referer.into());
    h.insert("Accept".into(), "application/json".into());
    let body = host::http_request("GET", url, Some(h), None)?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn map_format(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or_default().to_ascii_uppercase().as_str() {
        "MOVIE" => "AnimeMovie",
        "OVA" => "OVA",
        _ => "Anime",
    }
}

fn parse_cards(val: &Value) -> Vec<SearchResponse> {
    let arr = val
        .get("items")
        .or_else(|| val.get("results"))
        .or_else(|| val.get("data"))
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array());
    let Some(items) = arr else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|item| {
            let id = item
                .get("id")
                .or_else(|| item.get("seriesId"))
                .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(str::to_string)))?;
            let title = item
                .get("title")
                .and_then(|t| {
                    t.as_str()
                        .or_else(|| t.get("english").and_then(|v| v.as_str()))
                        .or_else(|| t.get("romaji").and_then(|v| v.as_str()))
                })?
                .to_string();
            let poster = item
                .get("poster")
                .or_else(|| item.get("coverImage"))
                .and_then(|v| v.as_str())
                .map(|s| fix_url(MAIN_URL, s));
            let year = item.get("year").and_then(|v| v.as_i64()).map(|y| y as i32);
            let tv_type = map_format(
                item.get("format")
                    .or_else(|| item.get("type"))
                    .and_then(|v| v.as_str()),
            );
            Some(SearchResponse {
                name: title,
                url: format!("{MAIN_URL}/anime|{id}"),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                year,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for AniPm {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec!["Anime".into(), "AnimeMovie".into(), "OVA".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Recently Aired".into(),
                    data: "latest".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Trending".into(),
                    data: "trending".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Airing This Week".into(),
                    data: "airing".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "movies".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Upcoming".into(),
                    data: "upcoming".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let key = if req.data.is_empty() { "latest" } else { req.data.as_str() };
        let url = match key {
            "latest" => format!("{MAIN_URL}/api/anime/latest-episodes?page={page}"),
            "airing" => format!("{MAIN_URL}/api/anime/airing-week"),
            "upcoming" => format!("{MAIN_URL}/api/anime/upcoming?page={page}"),
            "movies" => format!("{MAIN_URL}/api/anime/browse?sort=popular&format=MOVIE&page={page}&limit=30"),
            sort => format!("{MAIN_URL}/api/anime/browse?sort={sort}&page={page}&limit=30"),
        };
        let val = get_json(&url, &format!("{MAIN_URL}/"))?;
        let has_next = if key == "airing" {
            false
        } else {
            val.get("hasNextPage").and_then(|v| v.as_bool()).unwrap_or(true)
        };
        let list = parse_cards(&val);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Recently Aired".into()
                } else {
                    req.name
                },
                list,
                is_horizontal_images: req.horizontal_images,
            }],
            has_next,
        })
    }

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/api/anime/search?q={}", url_encode(query));
        let val = get_json(&url, &format!("{MAIN_URL}/"))?;
        Ok(parse_cards(&val))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let id = url
            .rsplit('|')
            .next()
            .unwrap_or(url)
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim();
        let val = get_json(&format!("{MAIN_URL}/api/anime/series/{id}?routes=e4"), &format!("{MAIN_URL}/"))?;
        let title = val
            .get("title")
            .and_then(|t| {
                t.as_str()
                    .or_else(|| t.get("english").and_then(|v| v.as_str()))
                    .or_else(|| t.get("romaji").and_then(|v| v.as_str()))
            })
            .unwrap_or("Anime")
            .to_string();
        let poster = val
            .get("poster")
            .and_then(|v| v.as_str())
            .map(|s| fix_url(MAIN_URL, s));
        let plot = val
            .get("description")
            .or_else(|| val.get("synopsis"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let anilist_id = val
            .get("anilistId")
            .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(str::to_string)))
            .unwrap_or_default();
        let format = val.get("format").and_then(|v| v.as_str());
        let tv_type = map_format(format);

        let mut episodes = Vec::new();
        if let Some(arr) = val.get("episodes").and_then(|v| v.as_array()) {
            for (idx, ep) in arr.iter().enumerate() {
                let num = ep
                    .get("number")
                    .or_else(|| ep.get("episode"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or((idx + 1) as u64) as u32;
                let ep_title = ep.get("title").and_then(|v| v.as_str()).map(str::to_string);
                episodes.push(Episode {
                    data: format!("{id}|{num}|sub|{anilist_id}"),
                    name: ep_title,
                    season: Some(1),
                    episode: Some(num),
                    poster_url: ep["thumbnail"].as_str().map(|s| fix_url(MAIN_URL, s)),
                    description: ep["description"].as_str().map(str::to_string),
                    run_time: ep["runtime"].as_u64().map(|n| n as u32),
                    air_date: ep["aired"].as_str().and_then(unix_ms),
                    ..Default::default()
                });
            }
        } else {
            let count = val
                .get("episodesCount")
                .or_else(|| val.get("totalEpisodes"))
                .and_then(|v| v.as_u64())
                .unwrap_or(1) as u32;
            for num in 1..=count.max(1) {
                episodes.push(Episode {
                    data: format!("{id}|{num}|sub|{anilist_id}"),
                    name: Some(format!("Episode {num}")),
                    season: Some(1),
                    episode: Some(num),
                    ..Default::default()
                });
            }
        }

        let dubbed = val["dubCount"].as_u64().unwrap_or(0) as u32;
        add_dubs(&mut episodes, |e| (e.episode? <= dubbed).then(|| e.data.replacen("|sub|", "|dub|", 1)));
        let ids = [("AniList", anilist_id), ("MyAnimeList", val["malId"].as_u64().map(|n| n.to_string()).unwrap_or_default())];

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            episodes,
            sync_ids: ids.into_iter().filter(|(_, id)| !id.is_empty()).map(|(k, id)| (k.to_string(), id)).collect(),
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let parts: Vec<&str> = data.split('|').collect();
        let series_id = parts.first().copied().unwrap_or_default();
        let ep = parts.get(1).copied().unwrap_or("1");
        let channel = parts.get(2).copied().unwrap_or("sub");
        let anilist_id = parts.get(3).copied().unwrap_or_default();

        let mut links = Vec::new();
        let bootstrap_url = format!(
            "{MAIN_URL}/api/anime/playback-bootstrap/settlar/{series_id}?ep={ep}&lang={channel}&backup=1"
        );
        if let Ok(boot) = get_json(&bootstrap_url, &format!("{MAIN_URL}/")) {
            if let Some(selection) = boot.get("settlarSelection").and_then(|v| v.as_str()) {
                if !selection.trim().is_empty() {
                    let sess_url = format!(
                        "{MAIN_URL}/api/anime/settlar/session?selection={}&provider=anipm&ep={ep}&channel={channel}&telemetry=0",
                        url_encode(selection)
                    );
                    if let Ok(sess) = get_json(&sess_url, &format!("{MAIN_URL}/")) {
                        if let Some(embed_url) = sess.get("embedUrl").and_then(|v| v.as_str()) {
                            if let Some(token) = between(embed_url, "t=", "&")
                                .or_else(|| embed_url.split("t=").nth(1))
                            {
                                let embed_api = format!(
                                    "https://embed.settlar.io/api/embed/session?t={}",
                                    token.trim()
                                );
                                if let Ok(resolved) = get_json(&embed_api, SETTLAR_REFERER) {
                                    if let Some(src) = resolved.get("source").and_then(|v| v.as_str()) {
                                        links.push(ExtractorLink {
                                            source: NAME.into(),
                                            name: "AniPm Settlar".into(),
                                            url: src.into(),
                                            referer: "https://embed.settlar.io/".into(),
                                            quality: 1080,
                                            is_m3u8: src.contains(".m3u8"),
                                            ..Default::default()
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(backup) = boot
                .get("backupEmbed")
                .and_then(|b| b.get("url").or_else(|| b.get("embedUrl")))
                .and_then(|v| v.as_str())
            {
                if backup.contains(".m3u8") || backup.contains(".mp4") {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "AniPm Backup".into(),
                        url: backup.into(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 1080,
                        is_m3u8: backup.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }

        if !anilist_id.is_empty() {
            if let Ok(beta) = get_json(
                &format!("{MAIN_URL}/api/anime/beta-server/{anilist_id}"),
                &format!("{MAIN_URL}/"),
            ) {
                if let Some(master) = beta
                    .get("masterUrl")
                    .or_else(|| beta.get("url"))
                    .and_then(|v| v.as_str())
                {
                    links.push(ExtractorLink {
                        source: NAME.into(),
                        name: "AniPm Multi Audio".into(),
                        url: master.into(),
                        referer: format!("{MAIN_URL}/"),
                        quality: 1080,
                        is_m3u8: master.contains(".m3u8"),
                        ..Default::default()
                    });
                }
            }
        }

        Ok(label_links(links))
    }
}

export_provider!(AniPm);
