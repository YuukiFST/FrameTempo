//! Grava o que o ajuste automático de latência decide.

use super::{App, Game};

impl App {
    /// Uma leitura do ajuste automático. Devolve se há um jogo em medição, que pede leituras frequentes.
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
        self.invalidate_live();
    }

    /// Versões antigas também ajustavam jogos rápidos demais para isso.
    pub(super) fn drop_harmful_cuts(&mut self) {
        let is_harmful = |game: &&Game| game.settings.is_precise() && game.settings.latency_cut > 0 && !game.settings.can_cut_latency();
        let names: Vec<String> = self.games.iter().filter(is_harmful).map(|game| game.name.clone()).collect();
        for name in names {
            self.apply_latency_cut(&name, 0);
        }
    }
}
