use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://torrentio.strem.fun";
const TMDB_API: &str = "https://api.themoviedb.org/3";
const TMDB_KEY: &str = "98ae14df2b8d8f8f8136499daf79f0e0";
const TMDB_IMG: &str = "https://image.tmdb.org/t/p/w500";
const TORRENTS_DB: &str = "https://torrentsdb.com";
const NAME: &str = "TorraStream";

#[derive(Default)]
pub struct TorraStream;

fn parse_tmdb_results(json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let Some(arr) = val.get("results").and_then(|v| v.as_array()) else {
        return vec![];
    };
    arr.iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(|v| v.as_u64())?;
            let media_type = item
                .get("media_type")
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| {
                    if item.get("first_air_date").is_some() {
                        "tv"
                    } else {
                        "movie"
                    }
                });
            if media_type == "person" {
                return None;
            }
            let title = item
                .get("title")
                .or_else(|| item.get("name"))
                .and_then(|v| v.as_str())?
                .to_string();
            let poster = item
                .get("poster_path")
                .and_then(|v| v.as_str())
                .map(|p| format!("{TMDB_IMG}{p}"));
            let is_anime = item
                .get("original_language")
                .and_then(|v| v.as_str())
                == Some("ja")
                && item
                    .get("genre_ids")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().any(|g| g.as_u64() == Some(16)))
                    .unwrap_or(false);
            let tv_type = if is_anime {
                "Anime"
            } else if media_type == "tv" {
                "TvSeries"
            } else {
                "Movie"
            };
            let year = item
                .get("release_date")
                .or_else(|| item.get("first_air_date"))
                .and_then(|v| v.as_str())
                .and_then(|d| d.get(..4))
                .and_then(|y| y.parse::<i32>().ok());
            Some(SearchResponse {
                name: title,
                url: format!("{TMDB_API}/{media_type}/{id}?api_key={TMDB_KEY}&append_to_response=external_ids"),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                year,
                ..Default::default()
            })
        })
        .collect()
}

fn parse_streams(json_str: &str, source_name: &str) -> Vec<ExtractorLink> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let Some(arr) = val.get("streams").and_then(|v| v.as_array()) else {
        return vec![];
    };
    arr.iter()
        .filter_map(|s| {
            let title = s
                .get("title")
                .or_else(|| s.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("Torrent");
            // The host rejects magnet links, so infoHash-only streams are skipped.
            let url = s
                .get("url")
                .and_then(|v| v.as_str())
                .filter(|u| !u.starts_with("magnet:"))?
                .to_string();
            let first_line = title.lines().next().unwrap_or(title).to_string();
            let quality = if title.contains("2160") || title.contains("4K") || title.contains("4k") {
                2160
            } else if title.contains("1080") {
                1080
            } else if title.contains("720") {
                720
            } else {
                480
            };
            Some(ExtractorLink {
                source: source_name.into(),
                name: first_line,
                url,
                referer: format!("{MAIN_URL}/"),
                quality,
                is_m3u8: false,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for TorraStream {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "en".into(),
            supported_types: vec![
                "Movie".into(),
                "TvSeries".into(),
                "Anime".into(),
                "Torrent".into(),
            ],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Trending".into(),
                    data: "trending/all/day".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular Movies".into(),
                    data: "movie/popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Rated Movies".into(),
                    data: "movie/top_rated".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular TV Shows".into(),
                    data: "tv/popular".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Top Rated TV Shows".into(),
                    data: "tv/top_rated".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "discover/tv?with_genres=16&with_original_language=ja".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let base = if req.data.is_empty() {
            format!("{TMDB_API}/trending/all/day?api_key={TMDB_KEY}&region=US")
        } else if req.data.starts_with("http") {
            req.data.clone()
        } else {
            let trimmed = req.data.trim_start_matches('/');
            let sep = if trimmed.contains('?') { '&' } else { '?' };
            format!("{TMDB_API}/{trimmed}{sep}api_key={TMDB_KEY}")
        };
        let sep = if base.contains('?') { '&' } else { '?' };
        let url = format!("{base}{sep}page={page}");
        let body = host::http_get(&url)?;
        let list = parse_tmdb_results(&body);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Trending".into()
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
        let url = format!(
            "{TMDB_API}/search/multi?api_key={TMDB_KEY}&query={}&page={page}",
            url_encode(query)
        );
        let body = host::http_get(&url)?;
        Ok(parse_tmdb_results(&body))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let body = host::http_get(url)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let is_tv = url.contains("/tv/") || val.get("seasons").is_some();
        let title = val
            .get("title")
            .or_else(|| val.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let poster = val
            .get("poster_path")
            .and_then(|v| v.as_str())
            .map(|p| format!("{TMDB_IMG}{p}"));
        let plot = val
            .get("overview")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let imdb_id = val
            .get("external_ids")
            .and_then(|e| e.get("imdb_id"))
            .or_else(|| val.get("imdb_id"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        let mut episodes = Vec::new();
        if is_tv && !imdb_id.is_empty() {
            if let Some(seasons) = val.get("seasons").and_then(|v| v.as_array()) {
                for s in seasons {
                    let s_num = s.get("season_number").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    if s_num == 0 {
                        continue;
                    }
                    let ep_count = s.get("episode_count").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    for e_num in 1..=ep_count {
                        episodes.push(Episode {
                            data: format!("series|{imdb_id}:{s_num}:{e_num}"),
                            name: Some(format!("Episode {e_num}")),
                            season: Some(s_num),
                            episode: Some(e_num),
                            ..Default::default()
                        });
                    }
                }
            }
        }

        let year = val
            .get("release_date")
            .or_else(|| val.get("first_air_date"))
            .and_then(|v| v.as_str())
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse::<i32>().ok());
        let is_anime = val.get("original_language").and_then(|v| v.as_str()) == Some("ja")
            && val
                .get("genres")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().any(|g| g.get("id").and_then(|id| id.as_u64()) == Some(16)))
                .unwrap_or(false);
        let tv_type = if is_anime {
            "Anime"
        } else if is_tv {
            "TvSeries"
        } else {
            "Movie"
        };
        if episodes.is_empty() && !imdb_id.is_empty() {
            episodes.push(Episode {
                data: format!("movie|{imdb_id}"),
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
        })
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let (kind, id) = data.split_once('|').unwrap_or(("movie", data));
        if id.is_empty() {
            return Ok(vec![]);
        }
        let mut links = Vec::new();
        if let Ok(body) = host::http_get(&format!("{MAIN_URL}/stream/{kind}/{id}.json")) {
            links.extend(parse_streams(&body, "Torrentio"));
        }
        if let Ok(body) = host::http_get(&format!("{TORRENTS_DB}/stream/{kind}/{id}.json")) {
            links.extend(parse_streams(&body, "TorrentsDB"));
        }
        Ok(links)
    }
}

export_provider!(TorraStream);
