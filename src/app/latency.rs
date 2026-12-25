//! Writes what the automatic latency tuning decides.

use super::App;
use crate::settings::LimitSettings;
use crate::store::Store;
use crate::tuning::Tuning;

impl App {
    /// One reading of the automatic tuning. Returns whether a game is being measured, which needs frequent readings.
    pub fn tune(&mut self) -> bool {
        self.follow_games();
        let Some(memory) = &self.memory else { return false };
        let games = &self.games;
        let settings_of = |name: &str| games.iter().find(|game| !game.is_global() && game.name.eq_ignore_ascii_case(name)).map(|game| game.settings);
        if let Some((name, change)) = self.tuner.tick(memory, settings_of) {
            self.apply_tuning(&name, change);
        }
        self.tuner.is_sampling()
    }

    fn apply_tuning(&mut self, name: &str, change: Tuning) {
        let (Some(index), Some(profiles)) = (self.find(name), self.store.as_ref().and_then(Store::rtss)) else { return };
        let game = &mut self.games[index];
        let settings = match change {
            Tuning::LatencyCut(latency_cut) => LimitSettings { latency_cut, ..game.settings },
            Tuning::GpuRelief(is_relieving_gpu) => LimitSettings { is_relieving_gpu, ..game.settings },
        };
        let written = match change {
            Tuning::LatencyCut(latency_cut) => profiles.write_latency_cut(&game.name, latency_cut),
            Tuning::GpuRelief(_) => profiles.write_gpu_relief(&game.name, &settings),
        };
        match written {
            Ok(()) => game.settings = settings,
            Err(error) => self.report(&error),
        }
    }

    /// Version 1.0 profiles get today's waits, and the cut is learned again.
    pub(super) fn upgrade_outdated_profiles(&mut self) {
        let Some(profiles) = self.store.as_ref().and_then(Store::rtss) else { return };
        let mut failure = None;
        for game in self.games.iter_mut().filter(|game| profiles.is_outdated(&game.name)) {
            let settings = LimitSettings { latency_cut: 0, ..game.settings };
            match profiles.write(&game.name, &settings) {
                Ok(()) => game.settings = settings,
                Err(error) => failure = Some(error),
            }
        }
        if let Some(error) = failure {
            self.report(&error);
        }
    }
}
