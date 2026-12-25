//! What Steam's local store data says about a game. Since version 42 it is split in 256 files, `appcache\appinfo\appinfo_XX.vdf`;
//! version 41 was the single `appcache\appinfo.vdf`. Format: https://github.com/SteamDatabase/SteamAppInfo

use super::{Verdict, signatures};
use crate::win::{from_wide, wide};
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA1_ALG_HANDLE, BCryptHash};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};

const SINGLE_FILE_MAGIC: u32 = 0x0756_4429;
const SHARD_MAGIC: u32 = 0x0756_442A;
const SHARD_COUNT: u32 = 256;
const SHARD_HEADER: usize = 44;
/// The hash in front of the data of each game.
const SHA1: usize = 20;
/// The fields of an entry of the single file between its size and that hash.
const SINGLE_ENTRY_HEADER: usize = 40;
const LARGEST_ENTRY: u32 = 64 << 20;

const SINGLE_PLAYER: u32 = 2;
const VALVE_ANTI_CHEAT: u32 = 8;
const MMO: u32 = 20;
const ONLINE_PVP: u32 = 36;
const PVP: u32 = 49;
/// Cross-platform multiplayer, online co-op, LAN PvP and LAN co-op.
const PLAYED_OVER_A_NETWORK: [u32; 4] = [27, 38, 47, 48];
const MULTIPLAYER: u32 = 1;
const COOP: u32 = 9;
/// Shared screen, and its PvP and co-op kinds.
const SHARED_SCREEN: [u32; 3] = [24, 37, 39];
const IN_APP_PURCHASES: u32 = 35;

struct StoreInfo {
    categories: Vec<u32>,
    mentions_anticheat: bool,
}

pub fn inspect(folder: &str, steamapps: &Path) -> Verdict {
    let Some(apps) = apps_installed_in(folder, steamapps).filter(|apps| !apps.is_empty()) else {
        return Verdict::Doubt("Steam doesn't list it as installed");
    };
    let Some(cache) = steam_directory().map(|steam| steam.join("appcache")) else {
        return Verdict::Doubt("Steam's folder wasn't found");
    };
    let verdict_of = |app| store_info(app, &cache).map_or(Verdict::Doubt("Steam's data about it can't be read"), |info| info.verdict());
    apps.into_iter().map(verdict_of).max().unwrap_or(Verdict::Unknown)
}

impl StoreInfo {
    fn verdict(&self) -> Verdict {
        let has = |category: u32| self.categories.contains(&category);
        if has(VALVE_ANTI_CHEAT) {
            Verdict::Protected(signatures::VAC)
        } else if self.mentions_anticheat {
            Verdict::Doubt("Steam mentions an anticheat")
        } else if [MMO, ONLINE_PVP, PVP].into_iter().any(has) {
            Verdict::Doubt("Played online against others")
        } else if PLAYED_OVER_A_NETWORK.into_iter().any(has) {
            Verdict::Doubt("Played with others")
        } else if has(IN_APP_PURCHASES) {
            // Wuthering Waves and Blue Archive are online, and this is all that sets them apart from a single-player game.
            Verdict::Doubt("Sells items while you play")
        } else if !has(SINGLE_PLAYER) {
            Verdict::Doubt("Not a single-player game")
        } else if SHARED_SCREEN.into_iter().any(has) {
            Verdict::Unknown
        } else if has(MULTIPLAYER) || has(COOP) {
            // Some games, Monster Hunter: World among them, say no more than this about playing online.
            Verdict::Doubt("Played with others")
        } else {
            Verdict::Clean
        }
    }
}

/// `None` when any manifest can't be read, since it could be the one of this game.
fn apps_installed_in(folder: &str, steamapps: &Path) -> Option<Vec<u32>> {
    let mut apps = Vec::new();
    for entry in fs::read_dir(steamapps).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let Some(app) = name.strip_prefix("appmanifest_").and_then(|name| name.strip_suffix(".acf")) else { continue };
        let manifest = fs::read(entry.path()).ok()?;
        let manifest = String::from_utf8_lossy(&manifest);
        let installed_in = manifest.lines().find_map(|line| line.trim().strip_prefix("\"installdir\""))?.trim().trim_matches('"');
        // Some games are installed in a folder inside the one of another.
        if installed_in.split(['\\', '/']).next()?.to_lowercase() == folder.to_lowercase() {
            apps.push(app.parse().ok()?);
        }
    }
    Some(apps)
}

fn steam_directory() -> Option<PathBuf> {
    let (key, value) = (wide(r"Software\Valve\Steam"), wide("SteamPath"));
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: `size` gives the bytes of `buffer`, which lives until the call ends.
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buffer.as_mut_ptr().cast(), &mut size)
    };
    (status == 0).then(|| from_wide(&buffer).into())
}

fn store_info(app: u32, cache: &Path) -> Option<StoreInfo> {
    let shards = cache.join("appinfo");
    if shards.is_dir() { from_shard(app, &shards) } else { from_single_file(app, &cache.join("appinfo.vdf")) }
}

fn from_shard(app: u32, shards: &Path) -> Option<StoreInfo> {
    let shard = shard_of(app);
    let file = fs::read(shards.join(format!("appinfo_{shard:02x}.vdf"))).ok()?;
    let mut header = Reader(file.get(..SHARD_HEADER)?);
    let [magic, _universe, index, count, apps, index_size, string_count, strings_size, data_size] = header.u32s()?;
    if magic != SHARD_MAGIC || index != shard || count != SHARD_COUNT {
        return None;
    }
    let mut body = Reader(&file[SHARD_HEADER..]);
    let mut entries = Reader(body.take(index_size as usize)?);
    let strings = split_strings(body.take(strings_size as usize)?, string_count)?;
    let data = body.take(data_size as usize)?;
    for _ in 0..apps {
        let [entry_app, offset, size, summary_size] = entries.u32s()?;
        entries.take(summary_size as usize)?;
        if entry_app == app {
            let entry = data.get(offset as usize..)?.get(..size as usize)?;
            return parse(verified(entry)?, &strings);
        }
    }
    None
}

/// The finalizer of MurmurHash3, cut to one byte.
fn shard_of(app: u32) -> u32 {
    let mut hash = app;
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85EB_CA6B);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xC2B2_AE35);
    hash ^= hash >> 16;
    hash % SHARD_COUNT
}

fn from_single_file(app: u32, path: &Path) -> Option<StoreInfo> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let [magic, _universe, strings_low, strings_high] = read_u32s(&mut file)?;
    if magic != SINGLE_FILE_MAGIC {
        return None;
    }
    loop {
        let [entry_app] = read_u32s(&mut file)?;
        if entry_app == 0 {
            return None;
        }
        let [size] = read_u32s(&mut file)?;
        if entry_app != app {
            file.seek_relative(i64::from(size)).ok()?;
            continue;
        }
        if size > LARGEST_ENTRY {
            return None;
        }
        let mut entry = vec![0; size as usize];
        file.read_exact(&mut entry).ok()?;
        file.seek(SeekFrom::Start(u64::from(strings_high) << 32 | u64::from(strings_low))).ok()?;
        let [string_count] = read_u32s(&mut file)?;
        let mut strings = Vec::new();
        file.read_to_end(&mut strings).ok()?;
        return parse(verified(entry.get(SINGLE_ENTRY_HEADER..)?)?, &split_strings(&strings, string_count)?);
    }
}

fn read_u32s<const N: usize>(source: &mut impl Read) -> Option<[u32; N]> {
    let mut values = [0; N];
    for value in &mut values {
        let mut bytes = [0; 4];
        source.read_exact(&mut bytes).ok()?;
        *value = u32::from_le_bytes(bytes);
    }
    Some(values)
}

/// `None` when the table is cut short, which could turn one category into another.
fn split_strings(table: &[u8], count: u32) -> Option<Vec<&[u8]>> {
    let strings: Vec<&[u8]> = table.split(|&byte| byte == 0).collect();
    // The last piece is what follows the last zero.
    (strings.len() > count as usize).then_some(strings)
}

/// The data that follows its own SHA-1, or `None` when they don't match.
fn verified(entry: &[u8]) -> Option<&[u8]> {
    let (expected, data) = entry.split_at_checked(SHA1)?;
    let mut hash = [0; SHA1];
    // SAFETY: each size is the one of its slice, and there is no key.
    let status = unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, hash.as_mut_ptr(), SHA1 as u32) };
    (status == 0 && hash == expected).then_some(data)
}

/// Reads the binary KeyValues of one game. `None` if anything is out of place or the categories are missing.
fn parse(data: &[u8], strings: &[&[u8]]) -> Option<StoreInfo> {
    const MAP: u8 = 0;
    const TEXT: u8 = 1;
    const INTEGER: u8 = 2;
    const FLOAT: u8 = 3;
    const POINTER: u8 = 4;
    const COLOR: u8 = 6;
    const UNSIGNED_64: u8 = 7;
    const END: u8 = 8;
    const SIGNED_64: u8 = 10;
    const CATEGORIES: [&[u8]; 3] = [b"appinfo", b"common", b"category"];

    let mut data = Reader(data);
    let mut path: Vec<&[u8]> = Vec::new();
    let mut info = StoreInfo { categories: Vec::new(), mentions_anticheat: false };
    loop {
        let kind = data.take(1)?[0];
        if kind == END {
            if path.pop().is_none() {
                return (!info.categories.is_empty()).then_some(info);
            }
            continue;
        }
        let [key] = data.u32s()?;
        let key = *strings.get(key as usize)?;
        if path == CATEGORIES {
            info.categories.push(std::str::from_utf8(key).ok()?.strip_prefix("category_")?.parse().ok()?);
        }
        info.mentions_anticheat |= signatures::mentions_anticheat(&String::from_utf8_lossy(key).to_lowercase());
        match kind {
            MAP => path.push(key),
            TEXT => {
                let text = String::from_utf8_lossy(data.text()?).to_lowercase();
                info.mentions_anticheat |= signatures::mentions_anticheat(&text) || text.split(['\\', '/']).any(|name| signatures::owner(name).is_some());
            }
            INTEGER | FLOAT | POINTER | COLOR => drop(data.take(4)?),
            UNSIGNED_64 | SIGNED_64 => drop(data.take(8)?),
            _ => return None,
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn u32s<const N: usize>(&mut self) -> Option<[u32; N]> {
        read_u32s(&mut self.0)
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let text = self.take(self.0.iter().position(|&byte| byte == 0)?)?;
        self.take(1)?;
        Some(text)
    }
}
