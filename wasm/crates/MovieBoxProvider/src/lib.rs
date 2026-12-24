use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::{json, Value};

const MAIN_URL: &str = "https://apig.inmoviebox.com";
const NAME: &str = "MovieBox";
const USER_AGENT: &str =
    "com.community.oneroom/50020134 (Linux; U; Android 14; en_IN; Pixel 8; Build/UD1A.230803.041; Cronet/145.0.7582.0)";
// base64("NzZpUmwwN3MweFNOOWpxbUVXQXQ3OUVCSlp1bElRSXNWNjRGWnIyTw==")
const SECRET_KEY_B64: &str = "NzZpUmwwN3MweFNOOWpxbUVXQXQ3OUVCSlp1bElRSXNWNjRGWnIyTw==";

#[derive(Default)]
pub struct MovieBoxProvider;

// --- Minimal MD5 + HmacMD5 for x-client-token & x-tr-signature ---

const MD5_S: [u32; 64] = [
    7,12,17,22,7,12,17,22,7,12,17,22,7,12,17,22,
    5, 9,14,20,5, 9,14,20,5, 9,14,20,5, 9,14,20,
    4,11,16,23,4,11,16,23,4,11,16,23,4,11,16,23,
    6,10,15,21,6,10,15,21,6,10,15,21,6,10,15,21,
];

const MD5_K: [u32; 64] = [
    0xd76aa478,0xe8c7b756,0x242070db,0xc1bdceee,0xf57c0faf,0x4787c62a,0xa8304613,0xfd469501,
    0x698098d8,0x8b44f7af,0xffff5bb1,0x895cd7be,0x6b901122,0xfd987193,0xa679438e,0x49b40821,
    0xf61e2562,0xc040b340,0x265e5a51,0xe9b6c7aa,0xd62f105d,0x02441453,0xd8a1e681,0xe7d3fbc8,
    0x21e1cde6,0xc33707d6,0xf4d50d87,0x455a14ed,0xa9e3e905,0xfcefa3f8,0x676f02d9,0x8d2a4c8a,
    0xfffa3942,0x8771f681,0x6d9d6122,0xfde5380c,0xa4beea44,0x4bdecfa9,0xf6bb4b60,0xbebfbc70,
    0x289b7ec6,0xeaa127fa,0xd4ef3085,0x04881d05,0xd9d4d039,0xe6db99e5,0x1fa27cf8,0xc4ac5665,
    0xf4292244,0x432aff97,0xab9423a7,0xfc93a039,0x655b59c3,0x8f0ccc92,0xffeff47d,0x85845dd1,
    0x6fa87e4f,0xfe2ce6e0,0xa3014314,0x4e0811a1,0xf7537e82,0xbd3af235,0x2ad7d2bb,0xeb86d391,
];

fn md5(data: &[u8]) -> [u8; 16] {
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([chunk[4*i], chunk[4*i+1], chunk[4*i+2], chunk[4*i+3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f).wrapping_add(MD5_K[i]).wrapping_add(m[g]).rotate_left(MD5_S[i]),
            );
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

fn md5_hex(data: &[u8]) -> String {
    md5(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn hmac_md5(key: &[u8], data: &[u8]) -> [u8; 16] {
    let mut k_pad = [0u8; 64];
    if key.len() > 64 {
        let hk = md5(key);
        k_pad[..16].copy_from_slice(&hk);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }
    let mut i_pad = [0x36u8; 64];
    let mut o_pad = [0x5cu8; 64];
    for i in 0..64 {
        i_pad[i] ^= k_pad[i];
        o_pad[i] ^= k_pad[i];
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&i_pad);
    inner.extend_from_slice(data);
    let inner_hash = md5(&inner);

    let mut outer = Vec::with_capacity(64 + 16);
    outer.extend_from_slice(&o_pad);
    outer.extend_from_slice(&inner_hash);
    md5(&outer)
}

fn b64_encode_bytes(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn build_headers(method: &str, url: &str, body: Option<&str>) -> HashMap<String, String> {
    let ts = "1770000000000";
    let rev_ts: String = ts.chars().rev().collect();
    let x_client_token = format!("{ts},{}", md5_hex(rev_ts.as_bytes()));

    let after_scheme = url.split("://").nth(1).unwrap_or(url);
    let path_and_q = after_scheme.find('/').map(|i| &after_scheme[i..]).unwrap_or("/");
    let (path, q_raw) = path_and_q.split_once('?').unwrap_or((path_and_q, ""));
    let canonical_url = if q_raw.is_empty() {
        path.to_string()
    } else {
        let mut pairs: Vec<(&str, &str)> = q_raw
            .split('&')
            .filter(|s| !s.is_empty())
            .map(|p| p.split_once('=').unwrap_or((p, "")))
            .collect();
        pairs.sort_by(|a, b| a.0.cmp(b.0));
        let sorted_q: Vec<String> = pairs.into_iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("{path}?{}", sorted_q.join("&"))
    };

    let (body_len, body_hash) = match body {
        Some(b) => {
            let bytes = b.as_bytes();
            let trimmed = if bytes.len() > 102400 { &bytes[..102400] } else { bytes };
            (bytes.len().to_string(), md5_hex(trimmed))
        }
        None => (String::new(), String::new()),
    };

    let accept = "application/json";
    let content_type = "application/json";
    let canonical = format!(
        "{}\n{accept}\n{content_type}\n{body_len}\n{ts}\n{body_hash}\n{canonical_url}",
        method.to_ascii_uppercase()
    );
    let secret = host::base64_decode(SECRET_KEY_B64).unwrap_or_default();
    let sig = hmac_md5(secret.as_bytes(), canonical.as_bytes());
    let x_tr_sig = format!("{ts}|2|{}", b64_encode_bytes(&sig));

    let mut h = HashMap::new();
    h.insert("user-agent".into(), USER_AGENT.into());
    h.insert("accept".into(), accept.into());
    h.insert("content-type".into(), content_type.into());
    h.insert("x-client-token".into(), x_client_token);
    h.insert("x-tr-signature".into(), x_tr_sig);
    h.insert("x-client-status".into(), "0".into());
    h.insert("x-play-mode".into(), "2".into());
    h
}

fn parse_subjects(json_str: &str) -> Vec<SearchResponse> {
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    let arr = val
        .get("data")
        .and_then(|d| {
            d.get("items")
                .or_else(|| d.get("subjectList"))
                .or_else(|| d.get("list"))
        })
        .and_then(|v| v.as_array());
    let Some(items) = arr else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|item| {
            let id = item.get("subjectId").and_then(|v| v.as_str())?;
            let title = item.get("title").and_then(|v| v.as_str())?.to_string();
            let poster = item
                .get("cover")
                .and_then(|c| c.get("url"))
                .and_then(|v| v.as_str())
                .map(|s| fix_url(MAIN_URL, s));
            let st = item.get("subjectType").and_then(|v| v.as_i64()).unwrap_or(1);
            let genre = item.get("genre").and_then(|v| v.as_str()).unwrap_or("");
            let tv_type = if st == 2 {
                "TvSeries"
            } else if genre.to_ascii_lowercase().contains("anime") {
                "Anime"
            } else {
                "Movie"
            };
            let year = item
                .get("releaseDate")
                .and_then(|v| v.as_str())
                .and_then(|s| s.get(..4))
                .and_then(|y| y.parse::<i32>().ok());
            Some(SearchResponse {
                name: title,
                url: id.to_string(),
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                year,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for MovieBoxProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into(), "Live".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Trending Movies".into(),
                    data: "r|0|9167640870324258216".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Trending TV Shows".into(),
                    data: "r|1|9167640870324258216".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Popular".into(),
                    data: "c|1".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Movies".into(),
                    data: "c|2".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "TV Series".into(),
                    data: "c|3".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Anime".into(),
                    data: "c|4".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "r|0|9167640870324258216"
        } else {
            req.data.as_str()
        };
        let parts: Vec<&str> = data.split('|').collect();
        let body = if parts.first() == Some(&"r") && parts.len() >= 3 {
            let cat = parts[1];
            let tab_id = parts[2];
            let url = format!(
                "{MAIN_URL}/wefeed-mobile-bff/tab/ranking-list?tabId={tab_id}&categoryType={cat}&page={page}&perPage=20&restrictKid=0"
            );
            host::http_request("GET", &url, Some(build_headers("GET", &url, None)), None)?
        } else {
            let channel_id = parts.get(1).and_then(|s| s.split(';').next()).unwrap_or("1");
            let url = format!("{MAIN_URL}/wefeed-mobile-bff/subject-api/list");
            let payload = json!({
                "page": page,
                "perPage": 20,
                "channelId": channel_id,
            })
            .to_string();
            host::http_request(
                "POST",
                &url,
                Some(build_headers("POST", &url, Some(&payload))),
                Some(&payload),
            )?
        };
        let list = parse_subjects(&body);
        Ok(HomePageResponse {
            items: vec![HomePageList {
                name: if req.name.is_empty() {
                    "Trending Movies".into()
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
        let url = format!("{MAIN_URL}/wefeed-mobile-bff/subject-api/search/v2");
        let payload = json!({
            "keyword": query,
            "page": page,
            "perPage": 20,
            "subjectType": 0,
        })
        .to_string();
        let body = host::http_request(
            "POST",
            &url,
            Some(build_headers("POST", &url, Some(&payload))),
            Some(&payload),
        )?;
        Ok(parse_subjects(&body))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let subject_id = url.trim();
        let detail_url =
            format!("{MAIN_URL}/wefeed-mobile-bff/subject-api/detail?subjectId={subject_id}");
        let body = host::http_request(
            "GET",
            &detail_url,
            Some(build_headers("GET", &detail_url, None)),
            None,
        )?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let subj = val
            .get("data")
            .and_then(|d| d.get("subject").or(Some(d)))
            .unwrap_or(&Value::Null);

        let title = subj
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let poster = subj
            .get("cover")
            .and_then(|c| c.get("url"))
            .and_then(|v| v.as_str())
            .map(|s| fix_url(MAIN_URL, s));
        let plot = subj
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let year = subj
            .get("releaseDate")
            .and_then(|v| v.as_str())
            .and_then(|s| s.get(..4))
            .and_then(|y| y.parse::<i32>().ok());
        let st = subj.get("subjectType").and_then(|v| v.as_i64()).unwrap_or(1);

        let mut episodes = Vec::new();
        if let Some(seasons) = val
            .get("data")
            .and_then(|d| d.get("resource"))
            .and_then(|r| r.get("seasons"))
            .and_then(|s| s.as_array())
        {
            for season in seasons {
                let se = season.get("se").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                let max_ep = season.get("maxEp").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                for ep in 1..=max_ep {
                    episodes.push(Episode {
                        data: json!({ "subjectId": subject_id, "se": se, "ep": ep }).to_string(),
                        name: Some(format!("Episode {ep}")),
                        season: Some(se),
                        episode: Some(ep),
                        ..Default::default()
                    });
                }
            }
        }

        let tv_type = if st == 2 || !episodes.is_empty() {
            "TvSeries"
        } else {
            "Movie"
        };
        if episodes.is_empty() {
            episodes.push(Episode {
                data: json!({ "subjectId": subject_id, "se": 0, "ep": 0 }).to_string(),
                name: Some(title.clone()),
                season: Some(1),
                episode: Some(1),
                ..Default::default()
            });
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: subject_id.into(),
            api_name: NAME.into(),
            tv_type: tv_type.into(),
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let parsed: Value = serde_json::from_str(data).unwrap_or(Value::Null);
        let subject_id = parsed
            .get("subjectId")
            .and_then(|v| v.as_str())
            .unwrap_or(data);
        let se = parsed.get("se").and_then(|v| v.as_u64()).unwrap_or(0);
        let ep = parsed.get("ep").and_then(|v| v.as_u64()).unwrap_or(0);

        let url = format!(
            "{MAIN_URL}/wefeed-mobile-bff/subject-api/play-info/v2?subjectId={subject_id}&se={se}&ep={ep}"
        );
        let body = host::http_request("GET", &url, Some(build_headers("GET", &url, None)), None)?;
        let val: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

        let mut links = Vec::new();
        if let Some(streams) = val
            .get("data")
            .and_then(|d| d.get("streams"))
            .and_then(|s| s.as_array())
        {
            for s in streams {
                let Some(stream_url) = s.get("url").and_then(|v| v.as_str()) else {
                    continue;
                };
                if stream_url.is_empty() {
                    continue;
                }
                let res = s
                    .get("resolutions")
                    .and_then(|v| v.as_str())
                    .unwrap_or("1080P");
                let quality = res.trim_end_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().unwrap_or(1080);
                links.push(ExtractorLink {
                    source: NAME.into(),
                    name: format!("{NAME} {res}"),
                    url: stream_url.into(),
                    referer: format!("{MAIN_URL}/"),
                    quality,
                    is_m3u8: stream_url.contains(".m3u8"),
                    ..Default::default()
                });
            }
        }
        Ok(links)
    }
}

export_provider!(MovieBoxProvider);
