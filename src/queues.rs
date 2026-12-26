//! Keeps frames from piling up in front of the graphics card in the games on RTSS, which only waits when the game is early. The
//! NVIDIA driver does it from outside, with its Low Latency Mode.

use crate::nvidia::Driver;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Each change rereads all the settings of the driver, and two at once would undo one another.
static WRITING: Mutex<()> = Mutex::new(());

/// What the driver was told about each game since FrameTempo opened.
#[derive(Default)]
pub struct Queues {
    told: BTreeMap<String, bool>,
}

impl Queues {
    /// `games` are all the games on the list and whether RTSS limits them. Those no longer there go back to how they were.
    pub fn update(&mut self, games: impl Iterator<Item = (String, bool)>) {
        let wanted: BTreeMap<String, bool> = games.collect();
        let removed = self.told.iter().filter(|(game, is_short)| **is_short && !wanted.contains_key(*game)).map(|(game, _)| (game.clone(), false));
        let changed = wanted.iter().filter(|(game, is_short)| self.told.get(*game) != Some(is_short)).map(|(game, &is_short)| (game.clone(), is_short));
        let changes: Vec<(String, bool)> = removed.chain(changed).collect();
        self.told = wanted;
        if changes.is_empty() {
            return;
        }
        // Slow enough to be felt in the window. Without an NVIDIA card or with a driver that refuses, the tuning still has Reflex.
        std::thread::spawn(move || {
            let _writing = WRITING.lock();
            if let Some(driver) = Driver::open() {
                let _ = driver.shorten_queues(changes.iter().map(|(game, is_short)| (game.as_str(), *is_short)));
            }
        });
    }
}
