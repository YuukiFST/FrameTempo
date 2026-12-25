//! Writes what the automatic latency tuning decides.

use super::App;
use crate::settings::LimitSettings;

impl App {
    /// One reading of the automatic tuning. Returns whether a game is being measured, which needs frequent readings.
    pub fn tune(&mut self) -> bool {
        let Some(memory) = &self.memory else { return false };
        let games = &self.games;
        let settings_of = |name: &str| games.iter().find(|game| !game.is_global() && game.name.eq_ignore_ascii_case(name)).map(|game| game.settings);
        if let Some((name, latency_cut)) = self.tuner.tick(memory, settings_of) {
            self.apply_latency_cut(&name, latency_cut);
        }
        self.tuner.is_sampling()
    }

    fn apply_latency_cut(&mut self, name: &str, latency_cut: i32) {
        let (Some(index), Some(profiles)) = (self.find(name), &self.profiles) else { return };
        let game = &mut self.games[index];
        match profiles.write_latency_cut(&game.name, latency_cut) {
            Ok(()) => game.settings.latency_cut = latency_cut,
            Err(error) => self.report(&error),
        }
    }

    /// Version 1.0 profiles get today's waits, and the cut is learned again.
    pub(super) fn upgrade_outdated_profiles(&mut self) {
        let Some(profiles) = &self.profiles else { return };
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
