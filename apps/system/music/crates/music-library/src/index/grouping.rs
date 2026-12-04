use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use music_core::fold;

use crate::hash::stable_hash;

pub(crate) const VARIOUS_ARTISTS: &str = "Various Artists";
const VARIOUS_NAMES: [&str; 4] = ["various artists", "various", "va", "v.a."];
const DISC_WORDS: [&str; 4] = ["cd", "disc", "disk", "dvd"];

#[derive(Clone, Debug, Default)]
pub(crate) struct Member {
    pub(crate) id: i64,
    pub(crate) folder: PathBuf,
    pub(crate) file_name: String,
    pub(crate) album: Option<String>,
    pub(crate) album_artists: Vec<String>,
    pub(crate) artists: Vec<String>,
    pub(crate) genres: Vec<String>,
    pub(crate) compilation: bool,
    pub(crate) mb_release: Option<String>,
    pub(crate) year: Option<i64>,
    pub(crate) track: Option<i64>,
    pub(crate) disc: Option<i64>,
    pub(crate) disc_total: Option<i64>,
    pub(crate) codec: String,
    pub(crate) lossless: bool,
    pub(crate) bit_depth: Option<i64>,
    pub(crate) sample_rate: Option<i64>,
    pub(crate) duration_ms: i64,
    pub(crate) added_at: i64,
    pub(crate) cover: Option<String>,
    pub(crate) sort_album: Option<String>,
    pub(crate) sort_album_artist: Option<String>,
    pub(crate) sort_artist: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AlbumRow {
    pub(crate) id: i64,
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) artists: Vec<i64>,
    pub(crate) year: Option<i64>,
    pub(crate) compilation: bool,
    pub(crate) tracks: Vec<i64>,
    pub(crate) discs: i64,
    pub(crate) duration_ms: i64,
    pub(crate) codec: String,
    pub(crate) lossless: bool,
    pub(crate) bit_depth: Option<i64>,
    pub(crate) sample_rate: Option<i64>,
    pub(crate) artwork: Option<String>,
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) added_at: i64,
    pub(crate) sort_title: String,
    pub(crate) sort_artist: String,
    pub(crate) folded: String,
}

#[derive(Clone, Debug)]
pub(crate) struct NameRow {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) sort_name: String,
    pub(crate) folded: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Grouped {
    pub(crate) albums: Vec<AlbumRow>,
    pub(crate) artists: Vec<NameRow>,
    pub(crate) genres: Vec<NameRow>,
    pub(crate) track_artists: Vec<(i64, i64, i64)>,
    pub(crate) track_genres: Vec<(i64, i64)>,
}

#[derive(Default)]
struct Folds(HashMap<String, String>);

impl Folds {
    fn of(&mut self, text: &str) -> &str {
        if !self.0.contains_key(text) {
            self.0.insert(text.to_owned(), fold(text));
        }
        &self.0[text]
    }
}

fn is_various(folds: &mut Folds, name: &str) -> bool {
    VARIOUS_NAMES.contains(&folds.of(name))
}

pub(crate) fn group(members: Vec<Member>) -> Grouped {
    let mut grouped = Grouped::default();
    let mut folds = Folds::default();
    let mut artists: BTreeMap<i64, NameRow> = BTreeMap::new();
    let mut genres: BTreeMap<i64, NameRow> = BTreeMap::new();
    let mut albums: HashMap<String, Vec<Member>> = HashMap::new();
    for member in members {
        for (position, name) in member.artists.iter().enumerate() {
            if let Some(id) = remember(&mut folds, &mut artists, name, sort_of(&member, false)) {
                grouped.track_artists.push((member.id, position as i64, id));
            }
        }
        for name in &member.album_artists {
            remember(&mut folds, &mut artists, name, sort_of(&member, true));
        }
        let first_genre = grouped.track_genres.len();
        for name in &member.genres {
            if let Some(id) = remember(&mut folds, &mut genres, name, None)
                && !grouped.track_genres[first_genre..].contains(&(member.id, id))
            {
                grouped.track_genres.push((member.id, id));
            }
        }
        albums
            .entry(key(&mut folds, &member))
            .or_default()
            .push(member);
    }
    grouped.albums = albums
        .into_iter()
        .map(|(key, members)| album(&mut folds, &key, members, &mut artists))
        .collect();
    grouped.artists = artists.into_values().collect();
    grouped.genres = genres.into_values().collect();
    grouped
}

fn sort_of(member: &Member, album_artist: bool) -> Option<&str> {
    if album_artist {
        (member.album_artists.len() == 1)
            .then_some(member.sort_album_artist.as_deref())
            .flatten()
    } else {
        (member.artists.len() == 1)
            .then_some(member.sort_artist.as_deref())
            .flatten()
    }
}

fn remember(
    folds: &mut Folds,
    names: &mut BTreeMap<i64, NameRow>,
    name: &str,
    sort: Option<&str>,
) -> Option<i64> {
    let folded = folds.of(name);
    if folded.is_empty() || VARIOUS_NAMES.contains(&folded) {
        return None;
    }
    let id = stable_hash([folded]);
    let row = names.entry(id).or_insert_with(|| NameRow {
        id,
        name: name.to_owned(),
        sort_name: folded.to_owned(),
        folded: folded.to_owned(),
    });
    if let Some(sort) = sort
        .map(|sort| folds.of(sort))
        .filter(|sort| !sort.is_empty())
    {
        row.sort_name = sort.to_owned();
    }
    Some(id)
}

fn key(folds: &mut Folds, member: &Member) -> String {
    if let Some(release) = &member.mb_release {
        return format!("mb\u{1f}{release}");
    }
    let root = album_root(folds, &member.folder);
    let title = member
        .album
        .as_deref()
        .map(|album| folds.of(album).to_owned())
        .unwrap_or_else(|| format!("\u{1f}{}", root.display()));
    let artist = member.album_artists.join("\u{1f}");
    if member.album_artists.is_empty() || (member.compilation && is_various(folds, &artist)) {
        format!("dir\u{1f}{title}\u{1f}{}", root.display())
    } else {
        format!(
            "aa\u{1f}{}\u{1f}{title}\u{1f}{}",
            folds.of(&artist),
            root.display()
        )
    }
}

fn album_root(folds: &mut Folds, folder: &Path) -> PathBuf {
    let is_disc = folder.file_name().is_some_and(|name| {
        let name = folds.of(&name.to_string_lossy());
        DISC_WORDS.iter().any(|word| {
            name.strip_prefix(word).is_some_and(|rest| {
                rest.trim_start_matches([' ', '_', '-', '.', '#'])
                    .starts_with(|character: char| character.is_ascii_digit())
            })
        })
    });
    match folder.parent() {
        Some(parent) if is_disc => parent.to_path_buf(),
        _ => folder.to_path_buf(),
    }
}

fn album(
    folds: &mut Folds,
    key: &str,
    mut members: Vec<Member>,
    artists: &mut BTreeMap<i64, NameRow>,
) -> AlbumRow {
    members.sort_by(|a, b| {
        (
            a.disc.unwrap_or(1),
            a.track.is_none(),
            a.track,
            &a.file_name,
        )
            .cmp(&(
                b.disc.unwrap_or(1),
                b.track.is_none(),
                b.track,
                &b.file_name,
            ))
    });
    let first = &members[0];
    let root = album_root(folds, &first.folder);
    let title = members
        .iter()
        .find_map(|member| member.album.clone())
        .unwrap_or_else(|| {
            root.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
    let named = members
        .iter()
        .find(|member| !member.album_artists.is_empty())
        .map(|member| member.album_artists.clone());
    let leads: Vec<&str> = members
        .iter()
        .filter_map(|member| member.artists.first().map(String::as_str))
        .collect();
    let shared_lead = leads
        .first()
        .filter(|lead| {
            let lead = folds.of(lead).to_owned();
            leads.iter().all(|other| folds.of(other) == lead)
        })
        .map(|lead| (*lead).to_owned());
    let flagged = members.iter().any(|member| member.compilation);
    let (artist_names, compilation) = match named {
        Some(names) if !names.iter().any(|name| is_various(folds, name)) => (names, flagged),
        Some(_) => (Vec::new(), true),
        None => match shared_lead {
            Some(lead) if !flagged => (vec![lead], false),
            _ => (Vec::new(), true),
        },
    };
    let artist = if artist_names.is_empty() {
        VARIOUS_ARTISTS.to_owned()
    } else {
        artist_names.join(", ")
    };
    let artist_ids = artist_names
        .iter()
        .filter_map(|name| remember(folds, artists, name, None))
        .collect();
    let sort_artist = members
        .iter()
        .find_map(|member| sort_of(member, true).map(|sort| folds.of(sort).to_owned()))
        .unwrap_or_else(|| folds.of(&artist).to_owned());
    let sort_title = members
        .iter()
        .find_map(|member| {
            member
                .sort_album
                .as_deref()
                .map(|sort| folds.of(sort).to_owned())
        })
        .unwrap_or_else(|| folds.of(&title).to_owned());
    let mut folders: Vec<PathBuf> = vec![root];
    for member in &members {
        if !folders.contains(&member.folder) {
            folders.push(member.folder.clone());
        }
    }
    let tagged_discs = members
        .iter()
        .flat_map(|member| [member.disc, member.disc_total])
        .flatten()
        .max();
    let discs = tagged_discs.unwrap_or_else(|| {
        let mut disc_folders: Vec<&Path> = members
            .iter()
            .map(|member| member.folder.as_path())
            .filter(|folder| album_root(folds, folder) != *folder)
            .collect();
        disc_folders.sort();
        disc_folders.dedup();
        i64::try_from(disc_folders.len()).unwrap_or(i64::MAX)
    });
    let codec = most_common(members.iter().map(|member| member.codec.clone())).unwrap_or_default();
    let same_codec = || members.iter().filter(|member| member.codec == codec);
    let folded_title = folds.of(&title).to_owned();
    AlbumRow {
        id: stable_hash([key]),
        folded: format!("{folded_title} | {}", folds.of(&artist)),
        title,
        artist,
        artists: artist_ids,
        year: most_common(members.iter().filter_map(|member| member.year)),
        compilation,
        tracks: members.iter().map(|member| member.id).collect(),
        discs: discs.max(1),
        duration_ms: members.iter().map(|member| member.duration_ms).sum(),
        bit_depth: same_codec().filter_map(|member| member.bit_depth).max(),
        sample_rate: same_codec().filter_map(|member| member.sample_rate).max(),
        lossless: members.iter().all(|member| member.lossless),
        codec,
        artwork: members.iter().find_map(|member| member.cover.clone()),
        folders,
        added_at: members
            .iter()
            .map(|member| member.added_at)
            .min()
            .unwrap_or_default(),
        sort_title,
        sort_artist,
    }
}

fn most_common<T: Ord + Clone>(values: impl Iterator<Item = T>) -> Option<T> {
    let mut counts: BTreeMap<T, usize> = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_default() += 1;
    }
    let most = counts.values().copied().max()?;
    counts
        .into_iter()
        .find(|(_, count)| *count == most)
        .map(|(value, _)| value)
}
