//! «Modo fiesta»: the players form teams and play a number of rounds (songs). Each round a
//! team gets the average of its players' points; the team with most points wins the round,
//! and the one with most rounds won (then most points) wins the party. With «por turnos»
//! only one player of each team sings each round, taking turns, which suits a party with
//! many people and few microphones.

use crate::i18n::{t, tf};

use super::*;
use crate::project::SongEntry;
use egui::RichText;
use std::collections::HashMap;

pub(super) const MAX_TEAMS: usize = 4;
pub(super) const TEAM_COLORS: [Color32; MAX_TEAMS] = [
    Color32::from_rgb(240, 80, 80),
    Color32::from_rgb(80, 150, 255),
    Color32::from_rgb(70, 210, 110),
    Color32::from_rgb(245, 200, 60),
];

fn default_team_name(k: usize) -> &'static str {
    [t("Equipo Rojo"), t("Equipo Azul"), t("Equipo Verde"), t("Equipo Amarillo")][k % MAX_TEAMS]
}

pub(super) struct Party {
    /// team names (2 to 4 teams)
    pub teams: Vec<String>,
    /// the team of each player, by name
    pub team_of: HashMap<String, usize>,
    /// songs in the party when they are chosen at random
    pub rounds: usize,
    /// songs at random (else the ones in the list)
    pub random: bool,
    /// one player of each team per round
    pub turns: bool,
    /// a party is being played
    pub active: bool,
    /// all the players, kept while only some of them sing each round
    pub roster: Option<String>,
}

impl Default for Party {
    fn default() -> Self {
        Party {
            teams: vec![default_team_name(0).to_string(), default_team_name(1).to_string()],
            team_of: HashMap::new(),
            rounds: 5,
            random: true,
            turns: false,
            active: false,
            roster: None,
        }
    }
}

impl Party {
    pub fn from_config(c: &crate::config::Config) -> Party {
        let mut p = Party::default();
        if let Some(v) = c.get("fiesta_equipos").filter(|v| !v.is_empty()) {
            let names: Vec<String> = v.split('|').map(std::string::ToString::to_string).take(MAX_TEAMS).collect();
            if names.len() >= 2 {
                p.teams = names;
            }
        }
        if let Some(v) = c.get("fiesta_jugadores") {
            for part in v.split('|') {
                if let Some((n, k)) = part.rsplit_once(':') {
                    if let Ok(k) = k.parse::<usize>() {
                        p.team_of.insert(n.to_string(), k);
                    }
                }
            }
        }
        p.rounds = (c.get_f32("fiesta_rondas", 5.0) as usize).clamp(1, 20);
        p.random = c.get("fiesta_azar") != Some("0");
        p.turns = c.get("fiesta_turnos") == Some("1");
        p
    }

    pub fn to_config(&self, c: &mut crate::config::Config) {
        c.set("fiesta_equipos", self.teams.iter().map(|n| n.replace('|', " ")).collect::<Vec<_>>().join("|"));
        c.set("fiesta_jugadores", self.team_of.iter().map(|(n, k)| format!("{}:{k}", n.replace('|', " "))).collect::<Vec<_>>().join("|"));
        c.set("fiesta_rondas", self.rounds);
        c.set("fiesta_azar", if self.random { "1" } else { "0" });
        c.set("fiesta_turnos", if self.turns { "1" } else { "0" });
    }

    /// The team of a player: the one chosen for them, else by their place (1st red, 2nd blue…).
    pub fn team(&self, name: &str, place: usize) -> usize {
        self.team_of.get(name).copied().unwrap_or(place) % self.teams.len().max(1)
    }

    pub fn color(&self, k: usize) -> Color32 {
        TEAM_COLORS[k % MAX_TEAMS]
    }

    pub fn name(&self, k: usize) -> String {
        match self.teams.get(k) {
            Some(n) if !n.trim().is_empty() => n.trim().to_string(),
            _ => default_team_name(k).to_string(),
        }
    }
}

/// The points of each team in one round: the average of its players' points.
/// `scores` are (player, team, points); the result is one entry per team that sang.
pub(super) fn team_points(scores: &[(usize, u32)], teams: usize) -> Vec<(usize, u32)> {
    (0..teams)
        .filter_map(|k| {
            let v: Vec<u32> = scores.iter().filter(|s| s.0 == k).map(|s| s.1).collect();
            (!v.is_empty()).then(|| (k, (v.iter().map(|x| *x as f64).sum::<f64>() / v.len() as f64).round() as u32))
        })
        .collect()
}

/// Rounds won and points of each team over several rounds, best first: (team, rounds, points).
/// A tied round counts for all the teams tied at the top.
pub(super) fn standings(rounds: &[Vec<(usize, u32)>], teams: usize) -> Vec<(usize, u32, u32)> {
    let mut v: Vec<(usize, u32, u32)> = (0..teams).map(|k| (k, 0, 0)).collect();
    for r in rounds {
        let top = r.iter().map(|x| x.1).max().unwrap_or(0);
        for &(k, pts) in r {
            if let Some(s) = v.get_mut(k) {
                s.2 += pts;
                if pts == top && top > 0 {
                    s.1 += 1;
                }
            }
        }
    }
    v.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)));
    v
}

impl App {
    /// Team of each player as they are now.
    fn party_team_of_singer(&self, k: usize) -> usize {
        self.singers.get(k).map(|s| self.game.party.team(&s.name, k)).unwrap_or(0)
    }

    /// The options of the party and its start button.
    pub(super) fn party_ui(&mut self, ui: &mut egui::Ui, shown: &[SongEntry]) {
        let dim = Color32::from_gray(160);
        ui.label(RichText::new(t("Formad equipos y jugad varias rondas: en cada canción, cada equipo se lleva la media de los puntos de sus jugadores. Gana el equipo que gane más rondas.")).color(dim));
        ui.add_space(6.0);
        let pool = self.random_pool(shown);
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(t("Equipos"));
            for n in 2..=MAX_TEAMS {
                if ui.selectable_label(self.game.party.teams.len() == n, n.to_string()).clicked() {
                    let p = &mut self.game.party;
                    while p.teams.len() < n {
                        p.teams.push(default_team_name(p.teams.len()).to_string());
                    }
                    p.teams.truncate(n);
                    changed = true;
                }
            }
        });
        // the teams and their players
        let teams = self.game.party.teams.len();
        egui::Grid::new("party_teams").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            for k in 0..teams {
                let col = self.game.party.color(k);
                let r = ui.add_sized([230.0, 40.0], egui::TextEdit::singleline(&mut self.game.party.teams[k]).text_color(col).font(egui::TextStyle::Heading));
                changed |= r.lost_focus();
                ui.horizontal_wrapped(|ui| {
                    for i in 0..self.singers.len() {
                        if self.party_team_of_singer(i) != k {
                            continue;
                        }
                        let s = &self.singers[i];
                        // click a player to move them to the next team
                        let b = egui::Button::new(RichText::new(&s.name).color(s.col()).strong()).stroke(egui::Stroke::new(2.0_f32, col)).corner_radius(16.0);
                        if ui.add(b).on_hover_text(t("Pulsa para pasarlo al siguiente equipo")).clicked() {
                            let name = s.name.clone();
                            self.game.party.team_of.insert(name, (k + 1) % teams);
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            }
        });
        let empty = (0..teams).filter(|k| !(0..self.singers.len()).any(|i| self.party_team_of_singer(i) == *k)).count();
        if empty > 0 {
            ui.label(RichText::new(t("Hay equipos sin jugadores: añade jugadores en «Jugadores» o pásalos de un equipo a otro.")).color(crate::theme::warn()));
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Canciones"));
            changed |= ui.selectable_value(&mut self.game.party.random, true, t("Al azar")).changed();
            changed |= ui.selectable_value(&mut self.game.party.random, false, tf("Las de la lista ({})", &[self.game.playlist.len().to_string()])).changed();
        });
        if self.game.party.random {
            ui.horizontal(|ui| {
                ui.label(t("Rondas"));
                let kiosk = self.kiosk_on();
                changed |= super::look::value_slider(ui, kiosk, &mut self.game.party.rounds, 1..=20, |v| format!("{v:.0}")).changed();
            });
            ui.label(RichText::new(t("Se eligen entre las canciones que se ven ahora en la rejilla (con la búsqueda y el orden que tengas).")).small().color(dim));
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("⚙ Criterios")).on_hover_text(t("Cómo tienen que ser las canciones al azar: idioma, año, género…")).clicked() {
                    self.game.kv.menu = Some(kiosk::KMenu::Random);
                }
                if pool.is_empty() {
                    ui.label(RichText::new(t("Ninguna canción cumple estos criterios: quita alguno.")).color(crate::theme::warn()));
                } else if self.game.random.on() {
                    ui.label(format!("{} ({})", self.game.random.summary(), pool.len()));
                }
            });
        }
        let many = (0..teams).any(|k| (0..self.singers.len()).filter(|i| self.party_team_of_singer(*i) == k).count() > 1);
        changed |= ui
            .add_enabled(many, egui::Checkbox::new(&mut self.game.party.turns, t("Por turnos: en cada ronda canta un jugador de cada equipo")))
            .on_hover_text(t("Para muchos jugadores y pocos micrófonos: los de un mismo equipo se van turnando y pueden compartir micrófono"))
            .changed();
        if changed {
            self.save_config();
        }
        ui.add_space(10.0);
        let songs = if self.game.party.random { pool.len().min(self.game.party.rounds) } else { self.game.playlist.len() };
        let can = songs > 0 && empty < teams - 1 && !self.busy() && !self.dirty;
        let b = egui::Button::new(RichText::new(t("🎈 ¡Empieza la fiesta!")).size(24.0).strong().color(Color32::WHITE)).fill(self.th.accent.linear_multiply(0.8)).min_size(Vec2::new(300.0, 56.0));
        if ui.add_enabled(can, b).clicked() {
            self.party_start(shown);
        }
        self.game_dirty_ui(ui);
    }

    fn party_start(&mut self, shown: &[SongEntry]) {
        if self.game.party.random {
            let mut idx = self.random_pool(shown);
            game::Rng::from_clock().shuffle(&mut idx);
            self.game.playlist = idx.into_iter().take(self.game.party.rounds).map(|i| shown[i].clone()).collect();
        }
        if self.game.playlist.is_empty() {
            return;
        }
        // remember everyone's team by name
        for i in 0..self.singers.len() {
            let k = self.party_team_of_singer(i);
            self.game.party.team_of.insert(self.singers[i].name.clone(), k);
        }
        self.game.party.active = true;
        self.game.party.roster = self.game.party.turns.then(|| singers::singers_to_config(&self.singers));
        self.game.kv.menu = None;
        self.save_config();
        self.game_start();
    }

    /// With turns: the players of round `i` (one of each team).
    pub(super) fn party_set_turn(&mut self, i: usize) {
        let Some(roster) = self.game.party.roster.clone() else { return };
        if self.singing() {
            self.toggle_mic();
        }
        let all = singers::singers_from_config(Some(&roster), "");
        let teams = self.game.party.teams.len();
        let mut by_team: Vec<Vec<singers::Singer>> = (0..teams).map(|_| vec![]).collect();
        for (place, s) in all.into_iter().enumerate() {
            let k = self.game.party.team(&s.name, place);
            by_team[k].push(s);
        }
        self.singers = by_team
            .into_iter()
            .filter(|v| !v.is_empty())
            .map(|mut v| {
                let n = i % v.len();
                v.swap_remove(n)
            })
            .collect();
    }

    /// Who sings in round `i` with turns, as «Ana contra Luis».
    pub(super) fn party_turn_names(&self, i: usize) -> Option<String> {
        let roster = self.game.party.roster.as_ref()?;
        let all = singers::singers_from_config(Some(roster), "");
        let teams = self.game.party.teams.len();
        let mut names: Vec<Vec<String>> = vec![vec![]; teams];
        for (place, s) in all.iter().enumerate() {
            names[self.game.party.team(&s.name, place)].push(s.name.clone());
        }
        let v: Vec<String> = names.into_iter().filter(|v| !v.is_empty()).map(|v| v[i % v.len()].clone()).collect();
        Some(v.join(&format!(" {} ", t("contra"))))
    }

    /// The party is over (back to choosing songs): everyone back in the list of players.
    pub(super) fn party_end(&mut self) {
        if !self.game.party.active {
            return;
        }
        self.game.party.active = false;
        if let Some(r) = self.game.party.roster.take() {
            if self.singing() {
                self.toggle_mic();
            }
            self.singers = singers::singers_from_config(Some(&r), "");
        }
    }

    /// Team scores of a round just sung.
    pub(super) fn party_round_points(&self, scores: &[(String, Color32, u32)]) -> Vec<(usize, u32)> {
        let p = &self.game.party;
        let s: Vec<(usize, u32)> = scores.iter().enumerate().map(|(place, (n, _, pts))| (p.team(n, place), *pts)).collect();
        team_points(&s, p.teams.len())
    }

    /// The party's part of the results screen.
    pub(super) fn party_results(&self, ui: &mut egui::Ui) {
        let p = &self.game.party;
        let rounds: Vec<Vec<(usize, u32)>> = self.game.rounds.iter().map(|r| r.teams.clone()).collect();
        let Some(last) = rounds.last() else { return };
        let total = self.game.playlist.len();
        ui.label(RichText::new(tf("🎈 Fiesta · ronda {} de {}", &[rounds.len().to_string(), total.to_string()])).size(18.0).color(Color32::from_gray(170)));
        let top = last.iter().map(|x| x.1).max().unwrap_or(0);
        let winners: Vec<usize> = last.iter().filter(|x| x.1 == top).map(|x| x.0).collect();
        let msg = if top == 0 {
            t("Nadie ha puntuado en esta ronda").to_string()
        } else if winners.len() > 1 {
            t("¡Empate en esta ronda!").to_string()
        } else {
            tf("¡{} gana la ronda!", &[p.name(winners[0])])
        };
        let col = if winners.len() == 1 && top > 0 { p.color(winners[0]) } else { Color32::WHITE };
        ui.label(RichText::new(msg).size(34.0).strong().color(col));
        let mut sorted = last.clone();
        sorted.sort_by_key(|x| std::cmp::Reverse(x.1));
        ui.horizontal_wrapped(|ui| {
            for (k, pts) in sorted {
                ui.label(RichText::new(format!("{}  {}", p.name(k), pts)).size(22.0).color(p.color(k)).strong());
                ui.add_space(18.0);
            }
        });
        ui.add_space(6.0);
        let st = standings(&rounds, p.teams.len());
        let finished = rounds.len() >= total;
        if finished {
            if let Some(&(k, won, _)) = st.first() {
                let tie = st.get(1).map(|x| x.1 == won && x.2 == st[0].2).unwrap_or(false);
                let msg = if tie { t("¡La fiesta acaba en empate!").to_string() } else { tf("🏆 ¡{} gana la fiesta!", &[p.name(k)]) };
                ui.label(RichText::new(msg).size(40.0).strong().color(if tie { GOLD } else { p.color(k) }));
            }
        }
        egui::Grid::new("party_standings").num_columns(3).spacing([24.0, 4.0]).show(ui, |ui| {
            ui.label(RichText::new(t("Equipo")).color(Color32::from_gray(150)));
            ui.label(RichText::new(t("Rondas ganadas")).color(Color32::from_gray(150)));
            ui.label(RichText::new(t("Puntos")).color(Color32::from_gray(150)));
            ui.end_row();
            for (k, won, pts) in st {
                ui.label(RichText::new(p.name(k)).size(20.0).strong().color(p.color(k)));
                ui.label(RichText::new(won.to_string()).size(20.0));
                ui.label(RichText::new(pts.to_string()).size(20.0));
                ui.end_row();
            }
        });
        if !finished {
            if let Some(names) = self.party_turn_names(rounds.len()) {
                ui.label(RichText::new(tf("Siguiente ronda: {}", &[names])).size(18.0));
            }
        }
        ui.add_space(10.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teams_score_the_average_and_rounds_decide() {
        // team 0: 8000 and 6000 → 7000; team 1: 6500
        let r1 = team_points(&[(0, 8000), (0, 6000), (1, 6500)], 2);
        assert_eq!(r1, vec![(0, 7000), (1, 6500)]);
        let r2 = team_points(&[(0, 5000), (1, 9000)], 2);
        let r3 = team_points(&[(0, 7000), (1, 6000)], 2);
        // team 0 wins two rounds of three even with fewer points in total
        let st = standings(&[r1.clone(), r2.clone(), r3], 2);
        assert_eq!(st[0], (0, 2, 19000));
        assert_eq!(st[1], (1, 1, 21500));
        // a tie counts for both
        let st = standings(&[vec![(0, 100), (1, 100)]], 2);
        assert_eq!((st[0].1, st[1].1), (1, 1));
    }
}
