use std::collections::HashMap;

use phisher_common::*;
use ruststream_sdk::*;
use serde_json::Value;

const MAIN_URL: &str = "https://guten.hippitunes.pro";
const NAME: &str = "IStreamFlare";
const API_KEY: &str = "kC7V1f8QRaZyvYnh";
const USER_AGENT: &str = "Dalvik/2.1.0 (Linux; U; Android 14; Pixel 8 Pro Build/UD1A)";
// base64("aVNmIzIwMjQkWGs5QG1OcFFyU3RVdld4WXoxMjM0QWI=") = "iSf#2024$Xk9@mNpQrStUvWxYz1234Ab"
const SECRET_KEY: &[u8] = b"iSf#2024$Xk9@mNpQrStUvWxYz1234Ab";
const SALT: &[u8] = b"iStreamFlareSalt";

#[derive(Default)]
pub struct IStreamFlare;

// --- Minimal Pure-Rust Base64 + SHA-256 + PBKDF2-HMAC-SHA256 + AES-256-GCM ---

fn b64_decode_bytes(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for &b in input.as_bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, &val) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&val.to_be_bytes());
    }
    out
}

fn hmac_sha256_bytes(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_pad = [0u8; 64];
    if key.len() > 64 {
        let hk = sha256(key);
        k_pad[..32].copy_from_slice(&hk);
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
    let inner_hash = sha256(&inner);

    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&o_pad);
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

fn pbkdf2_hmac_sha256_256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut input = Vec::with_capacity(salt.len() + 4);
    input.extend_from_slice(salt);
    input.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256_bytes(password, &input);
    let mut t = u;
    for _ in 1..iterations {
        u = hmac_sha256_bytes(password, &u);
        for i in 0..32 {
            t[i] ^= u[i];
        }
    }
    t
}

const AES_SBOX: [u8; 256] = [
    0x63,0x7c,0x77,0x7b,0xf2,0x6b,0x6f,0xc5,0x30,0x01,0x67,0x2b,0xfe,0xd7,0xab,0x76,
    0xca,0x82,0xc9,0x7d,0xfa,0x59,0x47,0xf0,0xad,0xd4,0xa2,0xaf,0x9c,0xa4,0x72,0xc0,
    0xb7,0xfd,0x93,0x26,0x36,0x3f,0xf7,0xcc,0x34,0xa5,0xe5,0xf1,0x71,0xd8,0x31,0x15,
    0x04,0xc7,0x23,0xc3,0x18,0x96,0x05,0x9a,0x07,0x12,0x80,0xe2,0xeb,0x27,0xb2,0x75,
    0x09,0x83,0x2c,0x1a,0x1b,0x6e,0x5a,0xa0,0x52,0x3b,0xd6,0xb3,0x29,0xe3,0x2f,0x84,
    0x53,0xd1,0x00,0xed,0x20,0xfc,0xb1,0x5b,0x6a,0xcb,0xbe,0x39,0x4a,0x4c,0x58,0xcf,
    0xd0,0xef,0xaa,0xfb,0x43,0x4d,0x33,0x85,0x45,0xf9,0x02,0x7f,0x50,0x3c,0x9f,0xa8,
    0x51,0xa3,0x40,0x8f,0x92,0x9d,0x38,0xf5,0xbc,0xb6,0xda,0x21,0x10,0xff,0xf3,0xd2,
    0xcd,0x0c,0x13,0xec,0x5f,0x97,0x44,0x17,0xc4,0xa7,0x7e,0x3d,0x64,0x5d,0x19,0x73,
    0x60,0x81,0x4f,0xdc,0x22,0x2a,0x90,0x88,0x46,0xee,0xb8,0x14,0xde,0x5e,0x0b,0xdb,
    0xe0,0x32,0x3a,0x0a,0x49,0x06,0x24,0x5c,0xc2,0xd3,0xac,0x62,0x91,0x95,0xe4,0x79,
    0xe7,0xc8,0x37,0x6d,0x8d,0xd5,0x4e,0xa9,0x6c,0x56,0xf4,0xea,0x65,0x7a,0xae,0x08,
    0xba,0x78,0x25,0x2e,0x1c,0xa6,0xb4,0xc6,0xe8,0xdd,0x74,0x1f,0x4b,0xbd,0x8b,0x8a,
    0x70,0x3e,0xb5,0x66,0x48,0x03,0xf6,0x0e,0x61,0x35,0x57,0xb9,0x86,0xc1,0x1d,0x9e,
    0xe1,0xf8,0x98,0x11,0x69,0xd9,0x8e,0x94,0x9b,0x1e,0x87,0xe9,0xce,0x55,0x28,0xdf,
    0x8c,0xa1,0x89,0x0d,0xbf,0xe6,0x42,0x68,0x41,0x99,0x2d,0x0f,0xb0,0x54,0xbb,0x16,
];

fn xtime(x: u8) -> u8 {
    (x << 1) ^ (((x >> 7) & 1) * 0x1b)
}

fn aes256_key_expand(key: &[u8; 32]) -> [u32; 60] {
    let mut w = [0u32; 60];
    for i in 0..8 {
        w[i] = u32::from_be_bytes([key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]]);
    }
    let rcon: [u32; 8] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];
    for i in 8..60 {
        let mut temp = w[i - 1];
        if i % 8 == 0 {
            temp = temp.rotate_left(8);
            let b = temp.to_be_bytes();
            temp = u32::from_be_bytes([
                AES_SBOX[b[0] as usize],
                AES_SBOX[b[1] as usize],
                AES_SBOX[b[2] as usize],
                AES_SBOX[b[3] as usize],
            ]) ^ (rcon[(i / 8) - 1] << 24);
        } else if i % 8 == 4 {
            let b = temp.to_be_bytes();
            temp = u32::from_be_bytes([
                AES_SBOX[b[0] as usize],
                AES_SBOX[b[1] as usize],
                AES_SBOX[b[2] as usize],
                AES_SBOX[b[3] as usize],
            ]);
        }
        w[i] = w[i - 8] ^ temp;
    }
    w
}

fn aes256_encrypt_block(rk: &[u32; 60], block: &[u8; 16]) -> [u8; 16] {
    let mut s = *block;
    let add_rk = |s: &mut [u8; 16], round: usize| {
        for c in 0..4 {
            let kb = rk[round * 4 + c].to_be_bytes();
            for r in 0..4 {
                s[c * 4 + r] ^= kb[r];
            }
        }
    };
    add_rk(&mut s, 0);
    for round in 1..=14 {
        for b in &mut s {
            *b = AES_SBOX[*b as usize];
        }
        // ShiftRows
        let t1 = s[1]; s[1] = s[5]; s[5] = s[9]; s[9] = s[13]; s[13] = t1;
        let t2 = s[2]; s[2] = s[10]; s[10] = t2;
        let t6 = s[6]; s[6] = s[14]; s[14] = t6;
        let t3 = s[15]; s[15] = s[11]; s[11] = s[7]; s[7] = s[3]; s[3] = t3;
        if round < 14 {
            for c in 0..4 {
                let i = c * 4;
                let (a0, a1, a2, a3) = (s[i], s[i + 1], s[i + 2], s[i + 3]);
                let xor_all = a0 ^ a1 ^ a2 ^ a3;
                s[i] ^= xor_all ^ xtime(a0 ^ a1);
                s[i + 1] ^= xor_all ^ xtime(a1 ^ a2);
                s[i + 2] ^= xor_all ^ xtime(a2 ^ a3);
                s[i + 3] ^= xor_all ^ xtime(a3 ^ a0);
            }
        }
        add_rk(&mut s, round);
    }
    s
}

fn decrypt_payload(encrypted_b64: &str) -> Result<String, String> {
    let decoded = b64_decode_bytes(encrypted_b64).ok_or("Invalid base64 payload")?;
    if decoded.len() < 28 {
        return Err("Encrypted payload too short".into());
    }
    let iv = &decoded[0..12];
    // decoded[12..28] is GCM tag; decoded[28..] is ciphertext
    let ct = &decoded[28..];
    let key = pbkdf2_hmac_sha256_256(SECRET_KEY, SALT, 10_000);
    let rk = aes256_key_expand(&key);

    let mut counter = [0u8; 16];
    counter[0..12].copy_from_slice(iv);
    counter[12..16].copy_from_slice(&2u32.to_be_bytes());

    let mut pt = Vec::with_capacity(ct.len());
    for chunk in ct.chunks(16) {
        let ks = aes256_encrypt_block(&rk, &counter);
        for (i, &c) in chunk.iter().enumerate() {
            pt.push(c ^ ks[i]);
        }
        let ctr = u32::from_be_bytes([counter[12], counter[13], counter[14], counter[15]])
            .wrapping_add(1);
        counter[12..16].copy_from_slice(&ctr.to_be_bytes());
    }
    String::from_utf8(pt).map_err(|e| e.to_string())
}

fn api_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("User-Agent".into(), USER_AGENT.into());
    h.insert("x-api-key".into(), API_KEY.into());
    h
}

fn get_decoded_json(url: &str) -> Result<String, String> {
    let raw = host::http_request("GET", url, Some(api_headers()), None)?;
    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
        if let Some(enc) = val.get("data").and_then(|v| v.as_str()) {
            return decrypt_payload(enc);
        }
    }
    Ok(raw)
}

fn parse_home_res_list(json_str: &str) -> Vec<SearchResponse> {
    let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(json_str) else {
        return vec![];
    };
    arr.into_iter()
        .filter_map(|item| {
            let title = item.get("name").and_then(|v| v.as_str())?.to_string();
            let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let tmdb_id = item.get("TMDB_ID").and_then(|v| v.as_str()).unwrap_or("");
            let content_type = item.get("content_type").and_then(|v| v.as_str()).unwrap_or("1");
            let url = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let poster = item
                .get("poster")
                .or_else(|| item.get("banner"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| fix_url(MAIN_URL, s));
            let is_anime = item
                .get("genres")
                .and_then(|v| v.as_str())
                .map(|g| g.to_ascii_lowercase().contains("anime"))
                .unwrap_or(false);
            let tv_type = if content_type == "1" {
                "Movie"
            } else if is_anime {
                "Anime"
            } else {
                "TvSeries"
            };
            let load_data = serde_json::json!({
                "id": id,
                "tmdbId": tmdb_id,
                "contentType": content_type,
                "url": url,
            })
            .to_string();
            Some(SearchResponse {
                name: title,
                url: load_data,
                api_name: NAME.into(),
                tv_type: tv_type.into(),
                poster_url: poster,
                ..Default::default()
            })
        })
        .collect()
}

impl Provider for IStreamFlare {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            name: NAME.into(),
            main_url: MAIN_URL.into(),
            lang: "hi".into(),
            supported_types: vec!["Movie".into(), "TvSeries".into(), "Anime".into()],
            has_main_page: true,
            main_pages: vec![
                MainPageRequest {
                    name: "Trending".into(),
                    data: "android/getTrending".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Recent Movies".into(),
                    data: "android/getRecentContentList/Movies/page".into(),
                    horizontal_images: false,
                },
                MainPageRequest {
                    name: "Recent Web Series".into(),
                    data: "android/getRecentContentList/WebSeries/page".into(),
                    horizontal_images: false,
                },
            ],
        }
    }

    fn get_main_page(&self, page: u32, req: MainPageRequest) -> Result<HomePageResponse, String> {
        let data = if req.data.is_empty() {
            "android/getTrending"
        } else {
            req.data.as_str()
        };
        let url = if data.ends_with("page") {
            let offset = (page.saturating_sub(1)) * 10;
            format!("{MAIN_URL}/{}{offset}", data.trim_end_matches("page"))
        } else {
            format!("{MAIN_URL}/{}", data.trim_start_matches('/'))
        };
        let decoded = get_decoded_json(&url)?;
        let list = parse_home_res_list(&decoded);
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

    fn search(&self, query: &str, _page: u32) -> Result<Vec<SearchResponse>, String> {
        let url = format!("{MAIN_URL}/android/searchContent/{}/1", url_encode(query));
        let decoded = get_decoded_json(&url)?;
        Ok(parse_home_res_list(&decoded))
    }

    fn load(&self, url: &str) -> Result<LoadResponse, String> {
        let load_obj: Value = serde_json::from_str(url).unwrap_or(Value::Null);
        let id = load_obj
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or(url);
        let content_type = load_obj
            .get("contentType")
            .and_then(|v| v.as_str())
            .unwrap_or("1");

        let is_movie = content_type == "1";
        let detail_url = if is_movie {
            format!("{MAIN_URL}/android/getMovieDetails/{id}")
        } else {
            format!("{MAIN_URL}/android/getWebSeriesDetails/{id}")
        };
        let detail_json = get_decoded_json(&detail_url)?;
        let detail: Value = serde_json::from_str(&detail_json).unwrap_or(Value::Null);

        let title = detail
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .to_string();
        let poster = detail
            .get("poster")
            .or_else(|| detail.get("banner"))
            .and_then(|v| v.as_str())
            .map(|s| fix_url(MAIN_URL, s));
        let plot = detail
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let year = detail
            .get("release_date")
            .and_then(|v| v.as_str())
            .and_then(|s| s.get(..4))
            .and_then(|y| y.parse::<i32>().ok());

        if is_movie {
            return Ok(with_details(LoadResponse {
                name: title.clone(),
                url: url.into(),
                api_name: NAME.into(),
                tv_type: "Movie".into(),
                plot,
                poster_url: poster,
                year,
                episodes: vec![Episode {
                    data: format!("{MAIN_URL}/android/getMoviePlayLinks/{id}"),
                    name: Some(title),
                    season: Some(1),
                    episode: Some(1),
                    ..Default::default()
                }],
                ..Default::default()
            }));
        }

        let mut episodes = Vec::new();
        let seasons_url = format!("{MAIN_URL}/android/getSeasons/{id}");
        if let Ok(seasons_json) = get_decoded_json(&seasons_url) {
            if let Ok(Value::Array(seasons)) = serde_json::from_str::<Value>(&seasons_json) {
                for (s_idx, season) in seasons.iter().enumerate() {
                    let Some(season_id) = season.get("id").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let season_num = season
                        .get("season_order")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or((s_idx + 1) as u32);
                    let eps_url = format!("{MAIN_URL}/android/getEpisodes/{season_id}");
                    if let Ok(eps_json) = get_decoded_json(&eps_url) {
                        if let Ok(Value::Array(eps)) = serde_json::from_str::<Value>(&eps_json) {
                            for (e_idx, ep) in eps.iter().enumerate() {
                                let Some(ep_id) = ep.get("id").and_then(|v| v.as_str()) else {
                                    continue;
                                };
                                let ep_num = ep
                                    .get("episoade_order")
                                    .and_then(|v| v.as_str())
                                    .and_then(|s| s.parse::<u32>().ok())
                                    .unwrap_or((e_idx + 1) as u32);
                                let ep_name = ep
                                    .get("Episoade_Name")
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string);
                                episodes.push(Episode {
                                    data: format!("{MAIN_URL}/android/getEpisodePlayLinks/{ep_id}"),
                                    name: ep_name,
                                    season: Some(season_num),
                                    episode: Some(ep_num),
                                    ..Default::default()
                                });
                            }
                        }
                    }
                }
            }
        }

        Ok(with_details(LoadResponse {
            name: title,
            url: url.into(),
            api_name: NAME.into(),
            tv_type: "TvSeries".into(),
            plot,
            poster_url: poster,
            year,
            episodes,
            ..Default::default()
        }))
    }

    fn load_links(&self, data: &str) -> Result<Vec<ExtractorLink>, String> {
        let decoded = get_decoded_json(data)?;
        let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&decoded) else {
            return Ok(vec![]);
        };
        let mut links = Vec::new();
        for item in arr {
            let Some(u) = item.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            if u.is_empty() {
                continue;
            }
            let link_name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(NAME)
                .to_string();
            let quality_str = item.get("quality").and_then(|v| v.as_str()).unwrap_or("");
            let quality = if quality_str.contains("2160") || quality_str.contains("4K") {
                2160
            } else if quality_str.contains("1080") {
                1080
            } else if quality_str.contains("720") {
                720
            } else if quality_str.contains("480") {
                480
            } else {
                1080
            };
            links.push(ExtractorLink {
                source: NAME.into(),
                name: link_name,
                url: u.into(),
                referer: format!("{MAIN_URL}/"),
                quality,
                is_m3u8: u.contains(".m3u8"),
                ..Default::default()
            });
        }
        Ok(resolve_links_list(links, MAIN_URL))
    }
}

export_provider!(IStreamFlare);
