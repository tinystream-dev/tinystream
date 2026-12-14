// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::{HashMap, HashSet};

use async_graphql::{InputObject, SimpleObject};

use crate::auth::User;
use crate::automation::media::{AddMediaKind, parse_media_release};
use crate::automation::sources::{Release, Sources};
use crate::config::LibraryKind;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

const LANE_LIMIT: usize = 24;
const BOOK_ENRICH_LIMIT: usize = 16;

#[derive(SimpleObject, Clone)]
pub struct AddMediaLibrary {
    pub name: String,
    pub kind: LibraryKind,
    pub managed: bool,
}

#[derive(SimpleObject, Clone)]
pub struct AddMediaItem {
    pub id: String,
    pub kind: AddMediaKind,
    pub title: String,
    pub raw_title: String,
    pub subtitle: Option<String>,
    pub year: Option<i64>,
    pub poster: Option<String>,
    pub overview: Option<String>,
    pub genres: Vec<String>,
    pub format: Option<String>,
    pub source: String,
    pub size: Option<i64>,
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    pub published: Option<i64>,
    pub page: Option<String>,
    pub link: String,
    pub info_hash: Option<String>,
    pub because: Option<String>,
    pub similarity_score: Option<f64>,
    pub in_library: bool,
    pub downloading: bool,
}

#[derive(SimpleObject)]
pub struct AddMediaCatalog {
    pub has_sources: bool,
    pub sources: Vec<String>,
    pub libraries: Vec<AddMediaLibrary>,
    pub recommendations: Vec<AddMediaItem>,
    pub shows: Vec<AddMediaItem>,
    pub movies: Vec<AddMediaItem>,
    pub books: Vec<AddMediaItem>,
    pub music: Vec<AddMediaItem>,
    pub errors: Vec<String>,
}

#[derive(InputObject)]
pub struct AddMediaDownloadInput {
    pub library: String,
    pub kind: AddMediaKind,
    pub title: String,
    pub poster: Option<String>,
    pub release: Release,
}

#[derive(Clone)]
struct TasteSeed {
    label: String,
    tokens: HashSet<String>,
    genres: HashSet<String>,
}

fn tokenize(s: &str) -> HashSet<String> {
    const STOP: &[&str] = &[
        "the",
        "and",
        "for",
        "with",
        "from",
        "that",
        "this",
        "into",
        "your",
        "vol",
        "volume",
        "part",
        "season",
        "episode",
        "complete",
        "batch",
        "digital",
        "retail",
        "epub",
        "flac",
        "mp3",
        "1080p",
        "720p",
        "2160p",
        "bluray",
        "web",
        "webdl",
        "ost",
        "soundtrack",
        "novel",
        "light",
        "book",
        "books",
        "edition",
        "series",
    ];

    s.to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !STOP.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_string)
        .collect()
}

fn normalize_key(s: &str) -> String {
    s.to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn score_similarity(item: &AddMediaItem, seeds: &[TasteSeed]) -> Option<(f64, String)> {
    let mut item_tokens = tokenize(&item.title);
    if let Some(sub) = &item.subtitle {
        item_tokens.extend(tokenize(sub));
    }
    let item_genres: HashSet<String> = item.genres.iter().map(|g| g.to_ascii_lowercase()).collect();

    if item_tokens.is_empty() && item_genres.is_empty() {
        return None;
    }

    let mut best_score = 0.0_f64;
    let mut best_reason = String::new();

    for seed in seeds {
        let mut score = 0.0_f64;

        if !item_tokens.is_empty() && !seed.tokens.is_empty() {
            let shared = item_tokens.intersection(&seed.tokens).count() as f64;
            if shared > 0.0 {
                let union = item_tokens.union(&seed.tokens).count() as f64;
                let jaccard = shared / union.max(1.0);
                score += jaccard * 3.0 + (shared * 0.45).min(1.8);
            }
        }

        if !item_genres.is_empty() && !seed.genres.is_empty() {
            let shared_g = item_genres.intersection(&seed.genres).count() as f64;
            if shared_g > 0.0 {
                score += (shared_g * 0.4).min(1.2);
            }
        }

        if score > best_score {
            best_score = score;
            best_reason = seed.label.clone();
        }
    }

    (best_score >= 0.4).then_some((best_score, best_reason))
}

fn rank_recommendations(items: &[AddMediaItem], seeds: &[TasteSeed], limit: usize) -> Vec<AddMediaItem> {
    let mut scored: Vec<(f64, AddMediaItem)> = items
        .iter()
        .filter(|it| !it.in_library)
        .filter_map(|it| {
            let (score, reason) = score_similarity(it, seeds)?;
            let mut rec = it.clone();
            rec.because = Some(reason);
            rec.similarity_score = Some((score * 100.0).round() / 100.0);
            Some((score, rec))
        })
        .collect();

    scored.sort_by(|(sa, a), (sb, b)| {
        sb.total_cmp(sa)
            .then_with(|| b.seeders.unwrap_or(0).cmp(&a.seeders.unwrap_or(0)))
            .then_with(|| b.published.unwrap_or(0).cmp(&a.published.unwrap_or(0)))
    });

    // Interleave top matches across categories so one category doesn't crowd out the rest.
    let mut by_kind: HashMap<AddMediaKind, Vec<AddMediaItem>> = HashMap::new();
    for (_, item) in scored {
        by_kind.entry(item.kind).or_default().push(item);
    }

    let order = [AddMediaKind::Show, AddMediaKind::Movie, AddMediaKind::Book, AddMediaKind::Music];
    let mut out = Vec::with_capacity(limit);
    let mut idx = 0usize;

    while out.len() < limit {
        let mut added_any = false;
        for kind in order {
            if let Some(list) = by_kind.get(&kind)
                && let Some(item) = list.get(idx)
            {
                out.push(item.clone());
                added_any = true;
                if out.len() >= limit {
                    break;
                }
            }
        }
        if !added_any {
            break;
        }
        idx += 1;
    }

    out
}

async fn load_taste_seeds(state: &AppState, libraries: &[String]) -> ApiResult<(Vec<TasteSeed>, HashSet<String>)> {
    let lib_set: HashSet<&str> = libraries.iter().map(String::as_str).collect();
    let mut seeds = Vec::new();
    let mut owned = HashSet::new();

    let video_rows: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT title, library, genres FROM items ORDER BY added_at DESC LIMIT 200")
            .fetch_all(&state.db)
            .await?;

    for (title, lib, genres) in video_rows {
        if !lib_set.contains(lib.as_str()) {
            continue;
        }
        owned.insert(normalize_key(&title));
        let parsed_genres: HashSet<String> = genres
            .as_deref()
            .and_then(|g| serde_json::from_str::<Vec<String>>(g).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|g| g.to_ascii_lowercase())
            .collect();
        let tokens = tokenize(&title);
        if !tokens.is_empty() || !parsed_genres.is_empty() {
            seeds.push(TasteSeed { label: title, tokens, genres: parsed_genres });
        }
    }

    let book_rows: Vec<(String, String, Option<String>, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT title, library, authors, series, subjects FROM books ORDER BY added_at DESC LIMIT 200")
            .fetch_all(&state.db)
            .await?;

    for (title, lib, authors, series, subjects) in book_rows {
        if !lib_set.contains(lib.as_str()) {
            continue;
        }
        owned.insert(normalize_key(&title));
        if let Some(s) = &series {
            owned.insert(normalize_key(s));
        }
        let mut tokens = tokenize(&title);
        if let Some(s) = &series {
            tokens.extend(tokenize(s));
        }
        if let Some(a) = &authors {
            if let Ok(list) = serde_json::from_str::<Vec<String>>(a) {
                for author in list {
                    tokens.extend(tokenize(&author));
                }
            } else {
                tokens.extend(tokenize(a));
            }
        }
        let parsed_genres: HashSet<String> = subjects
            .as_deref()
            .and_then(|g| serde_json::from_str::<Vec<String>>(g).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|g| g.to_ascii_lowercase())
            .collect();
        if !tokens.is_empty() || !parsed_genres.is_empty() {
            seeds.push(TasteSeed { label: title, tokens, genres: parsed_genres });
        }
    }

    let music_rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT al.title, al.library, ar.name, al.genres FROM albums al LEFT JOIN artists ar ON ar.id = al.artist_id ORDER BY al.added_at DESC LIMIT 200",
    )
    .fetch_all(&state.db)
    .await?;

    for (title, lib, artist, genres) in music_rows {
        if !lib_set.contains(lib.as_str()) {
            continue;
        }
        owned.insert(normalize_key(&title));
        let mut tokens = tokenize(&title);
        if let Some(a) = &artist {
            tokens.extend(tokenize(a));
        }
        let parsed_genres: HashSet<String> = genres
            .as_deref()
            .and_then(|g| serde_json::from_str::<Vec<String>>(g).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|g| g.to_ascii_lowercase())
            .collect();
        let label = match artist {
            Some(a) if !a.is_empty() => format!("{title} by {a}"),
            _ => title,
        };
        if !tokens.is_empty() || !parsed_genres.is_empty() {
            seeds.push(TasteSeed { label, tokens, genres: parsed_genres });
        }
    }

    Ok((seeds, owned))
}

pub async fn browse(
    state: &AppState,
    user: &User,
    query: Option<String>,
    kind_filter: Option<AddMediaKind>,
    source_filter: Option<String>,
) -> ApiResult<AddMediaCatalog> {
    if !user.permissions.manage_shows && !user.permissions.downloads && !user.permissions.request {
        return Err(ApiError::forbidden());
    }

    let config = state.config.current();
    let allowed_libs = user.libraries(state).await?;
    let libraries: Vec<AddMediaLibrary> = config
        .libraries
        .iter()
        .filter(|l| allowed_libs.contains(&l.name))
        .map(|l| AddMediaLibrary { name: l.name.clone(), kind: l.kind, managed: l.managed })
        .collect();

    let enabled_sources: Vec<_> = config.sources.iter().filter(|s| s.enabled).cloned().collect();
    let source_names: Vec<String> = enabled_sources.iter().map(|s| s.name.clone()).collect();
    let has_sources = !enabled_sources.is_empty();

    if !has_sources {
        return Ok(AddMediaCatalog {
            has_sources: false,
            sources: Vec::new(),
            libraries,
            recommendations: Vec::new(),
            shows: Vec::new(),
            movies: Vec::new(),
            books: Vec::new(),
            music: Vec::new(),
            errors: Vec::new(),
        });
    }

    let q = query.as_deref().map(str::trim).filter(|q| !q.is_empty()).map(str::to_string);
    let q_lower = q.as_deref().map(str::to_ascii_lowercase);
    let active_sources: Vec<_> = match source_filter.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => enabled_sources.into_iter().filter(|s| s.name.eq_ignore_ascii_case(name)).collect(),
        None => enabled_sources,
    };

    let tasks = active_sources.into_iter().map(|source| {
        let q = q.clone();
        async move {
            let result = match (&q, Sources::can_search(&source)) {
                (Some(term), true) => state.automation.sources.search(&source, term).await,
                _ => state.automation.sources.feed(&source).await,
            };
            (source.name, result)
        }
    });

    let mut raw_releases = Vec::new();
    let mut errors = Vec::new();
    let mut seen = HashSet::new();

    for (name, res) in futures::future::join_all(tasks).await {
        match res {
            Ok(releases) => {
                for r in releases {
                    if let Some(needle) = &q_lower
                        && !r.title.to_ascii_lowercase().contains(needle)
                    {
                        continue;
                    }
                    let key =
                        r.info_hash.clone().unwrap_or_else(|| format!("{}::{}", r.link, r.title.to_ascii_lowercase()));
                    if seen.insert(key) {
                        raw_releases.push(r);
                    }
                }
            },
            Err(e) => {
                tracing::warn!("addMedia source {name}: {e:#}");
                errors.push(format!("{name}: {e:#}"));
            },
        }
    }

    let active_downloads: Vec<(Option<String>, String)> = sqlx::query_as(
        "SELECT hash, link FROM downloads WHERE state IN ('downloading', 'seeding', 'paused') OR import_state IN ('pending', 'done', 'partial')",
    )
    .fetch_all(&state.db)
    .await?;

    let dl_hashes: HashSet<String> =
        active_downloads.iter().filter_map(|(h, _)| h.as_ref().map(|s| s.to_ascii_lowercase())).collect();
    let dl_links: HashSet<String> = active_downloads.iter().map(|(_, l)| l.clone()).collect();

    let (taste_seeds, owned_titles) = load_taste_seeds(state, &allowed_libs).await?;

    let mut items: Vec<AddMediaItem> = raw_releases
        .into_iter()
        .filter_map(|r| {
            let parsed = parse_media_release(&r);
            if let Some(filter) = kind_filter
                && parsed.kind != filter
            {
                return None;
            }
            let id = r.info_hash.clone().unwrap_or_else(|| format!("{}:{}", r.source, normalize_key(&r.title)));
            let in_library = owned_titles.contains(&normalize_key(&parsed.title));
            let downloading = r.info_hash.as_deref().is_some_and(|h| dl_hashes.contains(&h.to_ascii_lowercase()))
                || dl_links.contains(&r.link);

            Some(AddMediaItem {
                id,
                kind: parsed.kind,
                title: parsed.title,
                raw_title: r.title,
                subtitle: parsed.subtitle,
                year: parsed.year,
                poster: None,
                overview: None,
                genres: Vec::new(),
                format: parsed.format,
                source: r.source,
                size: r.size,
                seeders: r.seeders,
                leechers: r.leechers,
                published: r.published,
                page: r.page,
                link: r.link,
                info_hash: r.info_hash,
                because: None,
                similarity_score: None,
                in_library,
                downloading,
            })
        })
        .collect();

    items.sort_by(|a, b| {
        b.seeders
            .unwrap_or(0)
            .cmp(&a.seeders.unwrap_or(0))
            .then_with(|| b.published.unwrap_or(0).cmp(&a.published.unwrap_or(0)))
    });

    // Enrich top books via Apple Books + Open Library (cached).
    let book_indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.kind == AddMediaKind::Book)
        .map(|(i, _)| i)
        .take(BOOK_ENRICH_LIMIT)
        .collect();

    let enrich_tasks = book_indices.iter().map(|&idx| {
        let title = items[idx].title.clone();
        let author = items[idx].subtitle.as_deref().and_then(|s| {
            let first = s.split('·').next().unwrap_or(s).trim();
            let lower = first.to_ascii_lowercase();
            if lower.starts_with("vol") || lower.starts_with('v') { None } else { Some(first.to_string()) }
        });
        async move { (idx, crate::books::online::lookup_query(state, &title, author.as_deref()).await) }
    });

    for (idx, found) in futures::future::join_all(enrich_tasks).await {
        if let Some(meta) = found {
            let item = &mut items[idx];
            item.poster = meta.cover.or(item.poster.take());
            item.overview = meta.overview.or(item.overview.take());
            if !meta.subjects.is_empty() {
                item.genres = meta.subjects;
            }
            if item.year.is_none() {
                item.year = meta.date.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok());
            }
            if let Some(author) = meta.author {
                item.subtitle = match &item.subtitle {
                    Some(existing) if !existing.to_ascii_lowercase().contains(&author.to_ascii_lowercase()) => {
                        Some(format!("{author} · {existing}"))
                    },
                    None => Some(author),
                    other => other.clone(),
                };
            }
        }
    }

    let recommendations = if q.is_none() { rank_recommendations(&items, &taste_seeds, LANE_LIMIT) } else { Vec::new() };

    let mut shows = Vec::new();
    let mut movies = Vec::new();
    let mut books = Vec::new();
    let mut music = Vec::new();

    for item in items {
        match item.kind {
            AddMediaKind::Show if shows.len() < LANE_LIMIT => shows.push(item),
            AddMediaKind::Movie if movies.len() < LANE_LIMIT => movies.push(item),
            AddMediaKind::Book if books.len() < LANE_LIMIT => books.push(item),
            AddMediaKind::Music if music.len() < LANE_LIMIT => music.push(item),
            _ => {},
        }
    }

    Ok(AddMediaCatalog {
        has_sources,
        sources: source_names,
        libraries,
        recommendations,
        shows,
        movies,
        books,
        music,
        errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: AddMediaKind, title: &str, genres: &[&str], seeders: u32) -> AddMediaItem {
        AddMediaItem {
            id: id.into(),
            kind,
            title: title.into(),
            raw_title: title.into(),
            subtitle: None,
            year: None,
            poster: None,
            overview: None,
            genres: genres.iter().map(|g| (*g).to_string()).collect(),
            format: None,
            source: "feed".into(),
            size: None,
            seeders: Some(seeders),
            leechers: None,
            published: None,
            page: None,
            link: format!("magnet:?xt=urn:btih:{id}"),
            info_hash: Some(id.into()),
            because: None,
            similarity_score: None,
            in_library: false,
            downloading: false,
        }
    }

    #[test]
    fn ranks_cross_category_recommendations_by_similarity() {
        let seeds = vec![
            TasteSeed {
                label: "Spice and Wolf".into(),
                tokens: tokenize("Spice and Wolf"),
                genres: HashSet::from(["fantasy".into()]),
            },
            TasteSeed {
                label: "Chainsaw Man".into(),
                tokens: tokenize("Chainsaw Man"),
                genres: HashSet::from(["action".into()]),
            },
        ];

        let items = vec![
            item("b1", AddMediaKind::Book, "Spice and Wolf Spring Log", &["Fantasy"], 10),
            item("m1", AddMediaKind::Music, "Chainsaw Man Original Soundtrack", &[], 20),
            item("s1", AddMediaKind::Show, "Unrelated Cooking Show", &["Comedy"], 100),
        ];

        let recs = rank_recommendations(&items, &seeds, 10);
        assert_eq!(recs.len(), 2);
        let ids: HashSet<&str> = recs.iter().map(|r| r.id.as_str()).collect();
        assert!(ids.contains("b1"));
        assert!(ids.contains("m1"));
        assert!(!ids.contains("s1"));
    }
}
