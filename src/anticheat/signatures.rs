//! What each anticheat leaves on disk, in memory and among the services, and the games whose folder shows nothing.
//! Everything is compared in lowercase.

pub const VAC: &str = "VAC";
pub const VANGUARD: &str = "Vanguard";
pub const FACEIT: &str = "FACEIT";
pub const PUNKBUSTER: &str = "PunkBuster";
const EAC: &str = "Easy Anti-Cheat";
const BATTLEYE: &str = "BattlEye";
const RICOCHET: &str = "Ricochet";
const JAVELIN: &str = "EA Javelin";
const GAMEGUARD: &str = "nProtect GameGuard";
const XIGNCODE: &str = "XIGNCODE3";
const UNCHEATER: &str = "Uncheater";
const HOYO: &str = "HoYoverse's anticheat";
const ACE: &str = "Anti-Cheat Expert";
const TENPROTECT: &str = "TenProtect";
const NEAC: &str = "NetEase's anticheat";
const DENUVO: &str = "Denuvo Anti-Cheat";
const NEXON: &str = "BlackCipher";
const ANYBRAIN: &str = "Anybrain";
const HYPERION: &str = "Hyperion";
const BLIZZARD: &str = "Blizzard's anticheat";

type Table = [(&'static str, &'static str)];

const EXACT: &Table = &[
    ("start_protected_game.exe", EAC),
    ("eac_server64.dll", EAC),
    ("vgk", VANGUARD),
    ("vgc", VANGUARD),
    ("vgk.sys", VANGUARD),
    ("vgc.exe", VANGUARD),
    ("riot vanguard", VANGUARD),
    ("faceit", FACEIT),
    ("faceit.sys", FACEIT),
    ("faceit ac", FACEIT),
    ("faceitservice", FACEIT),
    ("faceitservice.exe", FACEIT),
    ("faceitclient.exe", FACEIT),
    ("tp3helper.exe", TENPROTECT),
    ("nep2.dll", NEAC),
    ("cerebro.dll", ANYBRAIN),
];

const PREFIXES: &Table = &[
    ("beservice", BATTLEYE),
    ("beclient", BATTLEYE),
    ("belauncher", BATTLEYE),
    ("bedaisy", BATTLEYE),
    ("faceit_", FACEIT),
    ("randgrid", RICOCHET),
    ("atvi-randgrid", RICOCHET),
    ("brynhildr", BLIZZARD),
    ("eaanticheat", JAVELIN),
    ("gameguard", GAMEGUARD),
    ("gamemon.", GAMEGUARD),
    ("npggnt", GAMEGUARD),
    ("nprotect", GAMEGUARD),
    ("xigncode", XIGNCODE),
    ("xhunter", XIGNCODE),
    ("uncheater", UNCHEATER),
    ("ucldr_", UNCHEATER),
    ("zksvc", UNCHEATER),
    ("mhyprot", HOYO),
    ("mhypbase", HOYO),
    ("hoyokprotect", HOYO),
    ("anticheatexpert", ACE),
    ("aceantibot", ACE),
    ("ace-base", ACE),
    ("ace-game", ACE),
    ("ace-guard", ACE),
    ("ace-service", ACE),
    ("ace-setup", ACE),
    ("ace-ats", ACE),
    ("ace-csi", ACE),
    ("ace-dfs", ACE),
    ("sguard32", ACE),
    ("sguard64", ACE),
    ("sguardsvc", ACE),
    ("tenprotect", TENPROTECT),
    ("tensafe", TENPROTECT),
    ("tenrsafe", TENPROTECT),
    ("tessafe", TENPROTECT),
    ("neacsafe", NEAC),
    ("neacclient", NEAC),
    ("equ8", "EQU8"),
    ("punkbuster", PUNKBUSTER),
    ("pnkbstr", PUNKBUSTER),
    ("pbsvc", PUNKBUSTER),
    ("pbsv.", PUNKBUSTER),
    ("pbcl.", PUNKBUSTER),
    ("denuvo-anti-cheat", DENUVO),
    ("denuvo anti-cheat", DENUVO),
    ("blackcipher", NEXON),
    ("blackcall", NEXON),
    ("blackcat64.", NEXON),
    ("ncguard", "NCGuard"),
    ("hshield", "HackShield"),
    ("anybrainsdk", ANYBRAIN),
    ("fredaikisanticheat", "Fredaikis Anti-Cheat"),
    ("eseadriver", "ESEA"),
    ("gamedriverx64", "Hotta Studio's anticheat"),
];

const SUFFIXES: &Table = &[(".xem", XIGNCODE), ("_be.exe", BATTLEYE), ("_eac.exe", EAC), ("_eac_eos.exe", EAC), ("-cod.exe", RICOCHET)];

const ANYWHERE: &Table = &[("easyanticheat", EAC), ("battleye", BATTLEYE)];

const GENERIC: [&str; 4] = ["anticheat", "anti-cheat", "anti_cheat", "anti cheat"];

const PROTECTED_GAMES: &[(&str, &[&str])] = &[
    (
        VAC,
        &[
            "cs2.exe",
            "csgo.exe",
            "hl.exe",
            "hl2.exe",
            "cstrike_win64.exe",
            "dod_win64.exe",
            "hl2mp_win64.exe",
            "tf.exe",
            "tf_win64.exe",
            "tf2classified_win64.exe",
            "tf_goldrush_win64.exe",
            "gmod.exe",
            "dota2.exe",
            "left4dead.exe",
            "left4dead2.exe",
            "deadlock.exe",
            "project8.exe",
            "iw4mp.exe",
            "iw5mp.exe",
            "blackopsmp.exe",
            "t6mp.exe",
            "t6zm.exe",
            "iw6mp64_ship.exe",
            "s2_mp64_ship.exe",
            "iw7_ship.exe",
            "blackops3.exe",
        ],
    ),
    (
        VANGUARD,
        &[
            "valorant.exe",
            "valorant-win64-shipping.exe",
            "league of legends.exe",
            "leagueclient.exe",
            "leagueclientux.exe",
            "lion.exe",
            "lion-win64-shipping.exe",
            "tftclient.exe",
            "tftclient-win64-shipping.exe",
        ],
    ),
    (
        BLIZZARD,
        &[
            "overwatch.exe",
            "overwatch launcher.exe",
            "wow.exe",
            "wow-64.exe",
            "wowb.exe",
            "wowt.exe",
            "wowt-64.exe",
            "wowclassic.exe",
            "diablo iii.exe",
            "diablo iii64.exe",
            "diablo iv.exe",
            "diabloimmortal.exe",
            "d2r.exe",
            "starcraft.exe",
            "sc2.exe",
            "sc2_x64.exe",
            "heroesofthestorm.exe",
            "heroesofthestorm_x64.exe",
            "hearthstone.exe",
        ],
    ),
    (
        EAC,
        &[
            "fortniteclient-win64-shipping.exe",
            "r5apex.exe",
            "r5apex_dx12.exe",
            "rustclient.exe",
            "deadbydaylight-win64-shipping.exe",
            "deadbydaylight-egs-shipping.exe",
            "discovery.exe",
            "huntgame.exe",
            "newworld.exe",
            "lostark.exe",
            "sotgame.exe",
            "smite.exe",
            "paladins.exe",
        ],
    ),
    (
        BATTLEYE,
        &[
            "rainbowsix.exe",
            "rainbowsix_vulkan.exe",
            "rainbowsixgame.exe",
            "destiny2.exe",
            "tslgame.exe",
            "escapefromtarkov.exe",
            "escapefromtarkovarena.exe",
            "gta5.exe",
            "gta5_enhanced.exe",
        ],
    ),
    (RICOCHET, &["cod.exe", "modernwarfare.exe", "blackopscoldwar.exe", "vanguard.exe"]),
    (JAVELIN, &["bf6.exe", "bf2042.exe", "bfv.exe", "bf1.exe", "fc24.exe", "fc25.exe", "fc26.exe"]),
    (PUNKBUSTER, &["bf3.exe", "bf4.exe", "bfh.exe"]),
    (HOYO, &["genshinimpact.exe", "yuanshen.exe", "starrail.exe", "zenlesszonezero.exe", "bh3.exe"]),
    (HYPERION, &["robloxplayerbeta.exe", "roblox.exe", "windows10universal.exe"]),
    (NEAC, &["marvel-win64-shipping.exe", "fragpunk.exe", "narakabladepoint.exe", "once_human.exe"]),
    (ACE, &["deltaforceclient-win64-shipping.exe", "uagame.exe"]),
    (NEXON, &["maplestory.exe"]),
    (GAMEGUARD, &["helldivers2.exe"]),
];

/// How the executables of online games with no anticheat file start.
const ONLINE_GAMES: [&str; 23] = [
    "pathofexile",
    "ffxiv",
    "gw2",
    "warframe",
    "osu!",
    "runescape",
    "osclient",
    "albion-online",
    "exefile",
    "aces",
    "worldoftanks",
    "worldofwarships",
    "wotblitz",
    "blackdesert",
    "starcitizen",
    "trove",
    "growtopia",
    "haloinfinite",
    "forzahorizon",
    "rocketleague",
    "crossfire",
    "vindictus",
    "lineage",
];

/// The numbers of GOG's games with no single-player mode, from `catalog.gog.com`: GWENT, Wolfenstein: Enemy Territory,
/// Screencheat, Söldner, Clone Carnage and The Past Within.
pub const GOG_ONLINE_GAMES: [&str; 6] = ["1971477531", "1126166849", "1207666493", "2118717843", "1159146122", "1273071930"];

/// The anticheat a file, folder, module or service name belongs to.
pub fn owner(name: &str) -> Option<&'static str> {
    let find = |table: &Table, matches: fn(&str, &str) -> bool| table.iter().find(|(pattern, _)| matches(name, pattern)).map(|&(_, anticheat)| anticheat);
    find(EXACT, |name, pattern| name == pattern)
        .or_else(|| find(PREFIXES, |name, pattern| name.starts_with(pattern)))
        .or_else(|| find(SUFFIXES, |name, pattern| name.ends_with(pattern)))
        .or_else(|| find(ANYWHERE, |name, pattern| name.contains(pattern)))
}

/// Whether the text speaks of an anticheat, known or not.
pub fn mentions_anticheat(text: &str) -> bool {
    GENERIC.iter().any(|word| text.contains(word))
}

pub fn protected_game(executable: &str) -> Option<&'static str> {
    PROTECTED_GAMES.iter().find(|(_, games)| games.contains(&executable)).map(|&(anticheat, _)| anticheat)
}

pub fn is_online_game(executable: &str) -> bool {
    ONLINE_GAMES.iter().any(|name| executable.starts_with(name))
}
