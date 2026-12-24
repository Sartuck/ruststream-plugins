//! Title ids, genres, cast, trailers and episode details that the sites themselves do not give.
use crate::{extract_quality, extract_year, parse_season_episode, url_encode};
use ruststream_sdk::{host, Episode, ExtractorLink, LoadResponse};
use serde_json::{json, Value};
use std::collections::HashMap;

const CINEMETA: &str = "https://v3-cinemeta.strem.io";
/// Enough choice for each quality; the app keeps 200 links in all and an add-on can send 500.
const MAX_PER_QUALITY: usize = 30;
// Without `node{id}` AniList leaves out the voice actors.
const ANILIST_FIELDS: &str = "id idMal title{romaji english native} synonyms seasonYear format episodes duration status \
    averageScore genres trailer{id site} streamingEpisodes{title thumbnail} \
    characters(sort:ROLE,perPage:12){edges{node{id} voiceActors(language:JAPANESE){name{full}}}}";

/// Fill in what the site left empty, from AniList (anime) or Cinemeta (the rest).
/// A title that is not clearly the same one is left alone: a wrong id would mark the wrong show as watched.
pub fn with_details(mut load: LoadResponse) -> LoadResponse {
    let kind = load.tv_type.to_ascii_lowercase();
    // AniList has one entry per season, so a page with several seasons has no single id there.
    let one_season = load.episodes.iter().all(|e| e.season == load.episodes[0].season);
    match kind.as_str() {
        "anime" | "animemovie" | "ova" if one_season => {
            if let Some(media) = find_anilist(&load) {
                apply_anilist(&mut load, &media);
            }
        }
        "movie" | "animemovie" | "tvseries" | "anime" | "ova" | "cartoon" | "asiandrama" => {
            if let Some(meta) = find_cinemeta(&load) {
                apply_cinemeta(&mut load, &meta);
            }
        }
        _ => {}
    }
    load
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn texts(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(text).collect()
}

/// Letters and digits only, so spelling differences like `:` and `-` do not matter.
fn key(title: &str) -> String {
    title.replace('&', "and").to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// `Download Dark (2017) Season 1 Hindi 720p` -> `Dark`
fn clean_title(title: &str, keep_season: bool) -> String {
    let mut out: Vec<&str> = Vec::new();
    for word in title.split(|c: char| c.is_whitespace() || "()[]{}|".contains(c)).filter(|w| !w.is_empty()) {
        let w = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if out.is_empty() && ["download", "watch"].contains(&w.as_str()) {
            continue;
        }
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let season = w == "season" || w.strip_prefix('s').is_some_and(|n| digits(n.split('e').next().unwrap_or("")));
        let stop = (w.len() == 4 && extract_year(&w).is_some())
            || w.strip_suffix('p').is_some_and(digits)
            || ["hindi", "dual", "dubbed", "subbed", "dub", "sub", "bluray", "webrip", "web-dl", "hdrip"].contains(&w.as_str())
            || (season && !keep_season);
        if stop && !out.is_empty() {
            break;
        }
        out.push(word);
    }
    out.join(" ").trim_end_matches(|c: char| !c.is_alphanumeric() && !"!?".contains(c)).to_string()
}

fn year_of(load: &LoadResponse) -> Option<i32> {
    load.year.or_else(|| extract_year(&load.name))
}

fn last_episode(load: &LoadResponse) -> Option<u32> {
    load.episodes.iter().filter_map(|e| e.episode).max()
}

/// The only item, or nothing when there is none or more than one.
fn only<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}

// --- AniList ---

fn find_anilist(load: &LoadResponse) -> Option<Value> {
    let id = |name: &str| load.sync_ids.get(name).and_then(|id| id.parse::<u64>().ok());
    let name = clean_title(&load.name, true);
    let filter = match (id("AniList"), id("MyAnimeList")) {
        (Some(id), _) => format!("id:{id}"),
        (_, Some(id)) => format!("idMal:{id}"),
        _ if key(&name).is_empty() => return None,
        _ => "search:$q".into(),
    };
    let by_name = filter == "search:$q";
    let vars = if by_name { "query($q:String)" } else { "query" };
    let body = json!({
        "query": format!("{vars}{{Page(perPage:10){{media({filter},type:ANIME){{{ANILIST_FIELDS}}}}}}}"),
        "variables": { "q": name },
    });
    let headers = HashMap::from([
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "application/json".to_string()),
    ]);
    let raw = host::http_request("POST", "https://graphql.anilist.co", Some(headers), Some(&body.to_string())).ok()?;
    let found: Value = serde_json::from_str(&raw).ok()?;
    let media = found["data"]["Page"]["media"].as_array()?;
    if by_name { pick_anilist(load, media) } else { media.first() }.cloned()
}

fn pick_anilist<'a>(load: &LoadResponse, media: &'a [Value]) -> Option<&'a Value> {
    let is_movie = load.tv_type.eq_ignore_ascii_case("AnimeMovie");
    let fits = |m: &&Value| {
        let year = match (year_of(load), m["seasonYear"].as_i64()) {
            (Some(a), Some(b)) => (i64::from(a) - b).abs() <= 1,
            _ => true,
        };
        // More episodes than the show has means that the page joins several seasons.
        let count = match (last_episode(load), m["episodes"].as_u64()) {
            (Some(last), Some(all)) => u64::from(last) <= all,
            _ => true,
        };
        year && count && (m["format"] == "MOVIE") == is_movie
    };
    let named = |wanted: String| {
        only(media.iter().filter(fits).filter(|m| {
            let t = &m["title"];
            let names = [&t["romaji"], &t["english"], &t["native"]].into_iter().filter_map(text).chain(texts(&m["synonyms"]));
            names.into_iter().any(|n| key(&n) == wanted)
        }))
    };
    named(key(&load.name)).or_else(|| named(key(&clean_title(&load.name, true))))
}

fn apply_anilist(load: &mut LoadResponse, m: &Value) {
    for (name, id) in [("AniList", &m["id"]), ("MyAnimeList", &m["idMal"])] {
        if let Some(id) = id.as_u64() {
            load.sync_ids.entry(name.into()).or_insert_with(|| id.to_string());
        }
    }
    let status = match m["status"].as_str() {
        // The app marks a completed show as finished after the last episode listed, so all must be there.
        Some("FINISHED") if last_episode(load).map(u64::from) == m["episodes"].as_u64() => Some("Completed"),
        Some("RELEASING" | "HIATUS") => Some("Ongoing"),
        _ => None,
    };
    let cast = m["characters"]["edges"].as_array().into_iter().flatten().filter_map(|e| text(&e["voiceActors"][0]["name"]["full"]));
    let trailer = text(&m["trailer"]["id"]).and_then(|id| match m["trailer"]["site"].as_str() {
        Some("youtube") => Some(format!("https://www.youtube.com/watch?v={id}")),
        Some("dailymotion") => Some(format!("https://www.dailymotion.com/video/{id}")),
        _ => None,
    });
    fill(
        load,
        texts(&m["genres"]),
        m["averageScore"].as_f64().map(|s| s as f32 / 10.0),
        m["duration"].as_u64().map(|n| n as u32),
        status,
        cast.collect(),
        trailer,
        m["seasonYear"].as_i64().map(|y| y as i32),
    );
    for s in m["streamingEpisodes"].as_array().into_iter().flatten() {
        // `Episode 3 - Killing Magic`
        let title = s["title"].as_str().unwrap_or_default();
        let (number, name) = title.split_once(" - ").unwrap_or((title, ""));
        let Some(number) = number.strip_prefix("Episode ").and_then(|n| n.trim().parse::<u32>().ok()) else { continue };
        for e in load.episodes.iter_mut().filter(|e| e.episode == Some(number)) {
            fill_episode(e, name, text(&s["thumbnail"]).map(|u| u.replacen("http://", "https://", 1)), None, None);
        }
    }
}

// --- Cinemeta ---

fn find_cinemeta(load: &LoadResponse) -> Option<Value> {
    let series = !matches!(load.tv_type.to_ascii_lowercase().as_str(), "movie" | "animemovie")
        && (load.episodes.len() > 1 || !load.tv_type.eq_ignore_ascii_case("cartoon"));
    let kind = if series { "series" } else { "movie" };
    let get = |url: String| serde_json::from_str::<Value>(&host::http_get(&url).ok()?).ok();
    let id = match load.sync_ids.get("Imdb") {
        Some(id) => id.clone(),
        None => {
            let name = clean_title(&load.name, false);
            if key(&name).is_empty() {
                return None;
            }
            let query = url_encode(&name).replace('+', "%20");
            let found = get(format!("{CINEMETA}/catalog/{kind}/top/search={query}.json"))?;
            text(&pick_cinemeta(load, series, found["metas"].as_array()?)?["id"])?
        }
    };
    let meta = get(format!("{CINEMETA}/meta/{kind}/{id}.json"))?["meta"].take();
    meta.is_object().then_some(meta)
}

fn pick_cinemeta<'a>(load: &LoadResponse, series: bool, metas: &'a [Value]) -> Option<&'a Value> {
    let wanted = [key(&load.name), key(&clean_title(&load.name, false))];
    let named = || metas.iter().filter(|m| m["name"].as_str().is_some_and(|n| wanted.contains(&key(n))));
    let year = |m: &Value| m["releaseInfo"].as_str().and_then(|r| r.get(..4)?.parse::<i32>().ok());
    let Some(y) = year_of(load) else { return only(named()) };
    // The year of a series page is often that of its latest season.
    only(named().filter(|m| year(m) == Some(y)))
        .or_else(|| only(named().filter(|m| year(m).is_some_and(|m| if series { m <= y + 1 } else { (m - y).abs() <= 1 }))))
}

/// `meta` is Cinemeta's own answer for one title.
pub fn apply_cinemeta(load: &mut LoadResponse, m: &Value) {
    if let Some(id) = text(&m["imdb_id"]) {
        load.sync_ids.entry("Imdb".into()).or_insert(id);
    }
    if let Some(id) = m["moviedb_id"].as_u64() {
        load.sync_ids.entry("Tmdb".into()).or_insert_with(|| id.to_string());
    }
    let status = match m["status"].as_str() {
        Some("Ended" | "Canceled") => Some("Completed"),
        Some("Continuing") => Some("Ongoing"),
        _ => None,
    };
    let trailer = text(&m["trailers"][0]["source"]).map(|id| format!("https://www.youtube.com/watch?v={id}"));
    fill(
        load,
        texts(&m["genres"]),
        m["imdbRating"].as_str().and_then(|r| r.parse().ok()),
        m["runtime"].as_str().and_then(|r| r.strip_suffix(" min")?.parse().ok()),
        status,
        texts(&m["cast"]),
        trailer,
        m["releaseInfo"].as_str().and_then(|r| r.get(..4)?.parse().ok()),
    );
    for v in m["videos"].as_array().into_iter().flatten() {
        let number = |k: &str| v[k].as_u64().map(|n| n as u32);
        let (Some(season), Some(episode)) = (number("season"), number("episode").or(number("number"))) else { continue };
        for e in load.episodes.iter_mut().filter(|e| e.season.unwrap_or(1) == season && e.episode == Some(episode)) {
            let name = v["name"].as_str().or(v["title"].as_str()).unwrap_or_default();
            let plot = text(&v["overview"]).or_else(|| text(&v["description"]));
            fill_episode(e, name, text(&v["thumbnail"]), plot, v["released"].as_str().and_then(unix_ms));
        }
    }
}

// --- shared ---

#[allow(clippy::too_many_arguments)]
fn fill(
    load: &mut LoadResponse,
    tags: Vec<String>,
    rating: Option<f32>,
    minutes: Option<u32>,
    status: Option<&str>,
    actors: Vec<String>,
    trailer: Option<String>,
    year: Option<i32>,
) {
    if load.tags.is_empty() {
        load.tags = tags;
    }
    if load.actors.is_empty() {
        load.actors = actors;
        load.actors.dedup();
    }
    if load.trailers.is_empty() {
        load.trailers.extend(trailer);
    }
    load.rating = load.rating.or(rating);
    load.duration = load.duration.or(minutes);
    load.year = load.year.or(year);
    load.status = load.status.take().or(status.map(str::to_string));
}

fn fill_episode(e: &mut Episode, name: &str, poster: Option<String>, plot: Option<String>, date: Option<i64>) {
    let old = e.name.as_deref().unwrap_or_default();
    // Some sites list whole-season files as numbered episodes, named `S01 - Zip` or `720p`.
    let is_file = extract_quality(old).is_some() || (parse_season_episode(old).0.is_some() && parse_season_episode(old).1.is_none());
    if is_file {
        return;
    }
    if !name.is_empty() && (old.is_empty() || e.episode.is_some_and(|n| old == format!("Episode {n}"))) {
        e.name = Some(name.into());
    }
    e.poster_url = e.poster_url.take().or(poster);
    e.description = e.description.take().or(plot);
    e.air_date = e.air_date.or(date);
}

/// Midnight UTC of a date like `2009-03-30T05:00:00.000Z`.
pub fn unix_ms(date: &str) -> Option<i64> {
    let mut parts = date.get(..10)?.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    // Counting years from March puts the leap day last.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some(days * 86_400_000)
}

/// Mark every episode as subbed and add a dubbed copy of those that `dub_data` gives an address for.
pub fn add_dubs(episodes: &mut Vec<Episode>, dub_data: impl Fn(&Episode) -> Option<String>) {
    let status = |s: &str| Some(s.to_string());
    let dub = |e: &Episode| Some(Episode { data: dub_data(e)?, dub_status: status("Dubbed"), ..e.clone() });
    let dubs: Vec<Episode> = episodes.iter().filter_map(dub).collect();
    episodes.iter_mut().for_each(|e| e.dub_status = status("Subbed"));
    episodes.extend(dubs);
}

/// Links from a Stremio add-on's answer for `id`, which is `tt123` or `tt123:season:episode`.
pub fn stremio_links(json: &str, id: &str, source: &str) -> Vec<ExtractorLink> {
    let mut numbers = id.split(':').skip(1).map(|n| n.parse::<u32>().ok());
    let episode = numbers.next().flatten().zip(numbers.next().flatten());
    let found: Value = serde_json::from_str(json).unwrap_or_default();
    let link = |s: &Value| {
        let title = ["title", "description", "name"].iter().find_map(|k| s[*k].as_str()).unwrap_or("Stream");
        let has = |tags: &[&str]| tags.iter().any(|t| title.to_lowercase().contains(t));
        let url = stremio_stream_url(s, episode)?;
        Some(ExtractorLink {
            source: source.into(),
            name: title.lines().next().unwrap_or(title).into(),
            quality: if has(&["2160", "4k"]) { 2160 } else if has(&["1080"]) { 1080 } else if has(&["720"]) { 720 } else { 480 },
            is_m3u8: url.contains(".m3u8"),
            url,
            ..Default::default()
        })
    };
    let mut links: Vec<ExtractorLink> = found["streams"].as_array().into_iter().flatten().filter_map(link).collect();
    let mut kept: HashMap<u32, usize> = HashMap::new();
    links.retain(|l| {
        let n = kept.entry(l.quality).or_default();
        *n += 1;
        *n <= MAX_PER_QUALITY
    });
    links
}

/// Address of a Stremio stream: its own, or a magnet link made from its hash.
/// `episode` is the season and episode asked for, if it is a series.
fn stremio_stream_url(s: &Value, episode: Option<(u32, u32)>) -> Option<String> {
    if let Some(url) = text(&s["url"]) {
        return Some(url);
    }
    let hash = text(&s["infoHash"])?;
    let mut lines = s["title"].as_str().or(s["description"].as_str()).unwrap_or_default().lines();
    let name = lines.next().unwrap_or_default();
    // shortcut: no packs, because the app plays the largest file of a torrent; allow them once it takes a file number.
    let is_pack = lines.next().is_some_and(|l| !l.contains('👤'));
    let other_episode = episode.is_some_and(|(s, e)| parse_season_episode(name) != (Some(s), Some(e)));
    if is_pack || other_episode {
        return None;
    }
    let trackers = texts(&s["sources"]);
    let trackers = trackers.iter().filter_map(|t| t.strip_prefix("tracker:")).map(|t| format!("&tr={}", url_encode(t)));
    Some(format!("magnet:?xt=urn:btih:{hash}&dn={}{}", url_encode(name).replace('+', "%20"), trackers.collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(name: &str, tv_type: &str, episodes: u32) -> LoadResponse {
        let episode = |n| Episode { season: Some(1), episode: Some(n), ..Default::default() };
        LoadResponse { name: name.into(), tv_type: tv_type.into(), episodes: (1..=episodes).map(episode).collect(), ..Default::default() }
    }

    #[test]
    fn release_words_are_cut_from_titles() {
        let clean = |t| clean_title(t, false);
        assert_eq!(clean("Download Inception (2010) Dual Audio {Hindi-English} 480p"), "Inception");
        assert_eq!(clean("Dark Season 1 Hindi 720p"), "Dark");
        assert_eq!(clean("Dark S01E02"), "Dark");
        assert_eq!(clean("1917 (2019)"), "1917");
        assert_eq!(clean("Blade Runner 2049"), "Blade Runner 2049");
        assert_eq!(clean("Top Gun: Maverick"), "Top Gun: Maverick");
        assert_eq!(clean_title("Mushoku Tensei Season 2 (Dub)", true), "Mushoku Tensei Season 2");
    }

    #[test]
    fn anime_needs_the_same_name_format_and_length() {
        let show = |id: u32, name: &str, format: &str, episodes: u32, year: u32| {
            json!({"id": id, "idMal": id + 1, "title": {"romaji": name}, "synonyms": [], "format": format, "episodes": episodes, "seasonYear": year})
        };
        let media = [show(1, "Hunter x Hunter", "TV", 62, 1999), show(2, "Hunter x Hunter (2011)", "TV", 148, 2011), show(3, "Bleach", "MOVIE", 1, 2006)];
        let id = |p: LoadResponse| pick_anilist(&p, &media).map(|m| m["id"].as_u64().unwrap());
        assert_eq!(id(page("Hunter x Hunter (2011)", "Anime", 148)), Some(2));
        assert_eq!(id(page("Hunter × Hunter", "Anime", 62)), None);
        assert_eq!(id(page("Hunter x Hunter", "Anime", 62)), Some(1));
        assert_eq!(id(page("Hunter x Hunter", "Anime", 148)), None);
        assert_eq!(id(page("Bleach", "Anime", 1)), None);
        assert_eq!(id(page("Bleach", "AnimeMovie", 1)), Some(3));
    }

    #[test]
    fn a_partly_listed_show_is_not_completed() {
        let m = json!({"id": 1, "idMal": 2, "status": "FINISHED", "episodes": 12, "averageScore": 90,
            "trailer": {"id": "x", "site": "youtube"}, "streamingEpisodes": [{"title": "Episode 2 - Fern", "thumbnail": "http://a.test/2.jpg"}]});
        let (mut part, mut all) = (page("A", "Anime", 5), page("A", "Anime", 12));
        apply_anilist(&mut part, &m);
        apply_anilist(&mut all, &m);
        assert_eq!((part.status, all.status.as_deref()), (None, Some("Completed")));
        assert_eq!((all.sync_ids["MyAnimeList"].as_str(), all.rating), ("2", Some(9.0)));
        assert_eq!(all.trailers, ["https://www.youtube.com/watch?v=x"]);
        assert_eq!((all.episodes[1].name.as_deref(), all.episodes[1].poster_url.as_deref()), (Some("Fern"), Some("https://a.test/2.jpg")));
    }

    #[test]
    fn films_with_the_same_name_need_a_year() {
        let metas = [json!({"id": "a", "name": "Heat", "releaseInfo": "1995"}), json!({"id": "b", "name": "Heat", "releaseInfo": "1986"})];
        let id = |name| pick_cinemeta(&page(name, "Movie", 1), false, &metas).map(|m| m["id"].as_str().unwrap());
        assert_eq!(id("Heat"), None);
        assert_eq!(id("Download Heat (1995) 720p"), Some("a"));
        assert_eq!(id("Heat (2020)"), None);
    }

    #[test]
    fn whole_season_files_keep_their_names() {
        let m = json!({"videos": [{"season": 1, "episode": 1, "name": "Pilot", "overview": "x", "released": "2009-03-30T05:00:00.000Z"}]});
        for (old, new, plot) in [(None, Some("Pilot"), true), (Some("Episode 1"), Some("Pilot"), true), (Some("S01 - Zip"), Some("S01 - Zip"), false), (Some("720p x264"), Some("720p x264"), false)] {
            let mut p = page("A", "TvSeries", 1);
            p.episodes[0].name = old.map(str::to_string);
            apply_cinemeta(&mut p, &m);
            assert_eq!((p.episodes[0].name.as_deref(), p.episodes[0].description.is_some()), (new, plot));
        }
        assert_eq!(unix_ms("2009-03-30T05:00:00.000Z"), Some(1_238_371_200_000));
        assert_eq!(unix_ms("2024-02-29"), Some(1_709_164_800_000));
        assert_eq!(unix_ms("1970-01-01"), Some(0));
    }

    #[test]
    fn dubbed_copies_follow_the_subbed_episodes() {
        let mut p = page("A", "Anime", 3);
        add_dubs(&mut p.episodes, |e| (e.episode < Some(3)).then(|| "dub".into()));
        let seen: Vec<_> = p.episodes.iter().map(|e| (e.episode.unwrap(), e.dub_status.as_deref().unwrap(), e.data.as_str())).collect();
        assert_eq!(seen, [(1, "Subbed", ""), (2, "Subbed", ""), (3, "Subbed", ""), (1, "Dubbed", "dub"), (2, "Dubbed", "dub")]);
    }

    #[test]
    fn torrents_of_other_episodes_and_packs_are_left_out() {
        let s = |title: &str| json!({"infoHash": "abc", "title": title, "sources": ["tracker:udp://t.test:1/announce", "dht:abc"]});
        let url = |title: &str, ep| stremio_stream_url(&s(title), ep);
        assert_eq!(url("Heat 1995\n👤 5", None).as_deref(), Some("magnet:?xt=urn:btih:abc&dn=Heat%201995&tr=udp%3A%2F%2Ft.test%3A1%2Fannounce"));
        assert!(url("Dark S01E02 1080p\n👤 5", Some((1, 2))).is_some());
        assert!(url("Dark S01E03 1080p\n👤 5", Some((1, 2))).is_none());
        assert!(url("Dark S01 1080p\nDark.S01E02.mkv\n👤 5", Some((1, 2))).is_none());
        let many = json!({"streams": vec![s("Heat 2160p\n👤 5"); 40].into_iter().chain([s("Heat 720p\n👤 5")]).collect::<Vec<_>>()});
        let links = stremio_links(&many.to_string(), "tt1", "X");
        assert_eq!((links.len(), links[30].quality), (31, 720));
        assert!(url("Mann Collection\nHeat.mkv\n👤 5", None).is_none());
    }
}
