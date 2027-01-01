//! Medals the players win in the game (first song, streaks, golden notes, high scores, songs
//! sung…). Kept per player name in the app's data folder, so they last between sessions.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub(super) struct Medal {
    pub id: &'static str,
    pub icon: &'static str,
    /// name and how to win it (Spanish; shown through t())
    pub name: &'static str,
    pub how: &'static str,
}

pub(super) const MEDALS: [Medal; 13] = [
    Medal { id: "primera", icon: "🎤", name: "Primera canción", how: "Canta una canción hasta el final" },
    Medal { id: "dorada", icon: "🌟", name: "Dorada perfecta", how: "Canta una nota dorada casi entera y afinada" },
    Medal { id: "racha20", icon: "🔥", name: "Racha de 20", how: "20 notas seguidas bien cantadas" },
    Medal { id: "racha50", icon: "☄", name: "Racha de 50", how: "50 notas seguidas bien cantadas" },
    Medal { id: "p7000", icon: "⭐", name: "7000 puntos", how: "Llega a 7000 puntos en una canción" },
    Medal { id: "p8500", icon: "💎", name: "8500 puntos", how: "Llega a 8500 puntos en una canción" },
    Medal { id: "p9500", icon: "🏆", name: "9500 puntos", how: "Llega a 9500 puntos en una canción" },
    Medal { id: "dificil", icon: "💪", name: "Sin red", how: "8000 puntos o más en Difícil o Estricto" },
    Medal { id: "diez", icon: "📚", name: "10 canciones", how: "Canta 10 canciones distintas" },
    Medal { id: "cincuenta", icon: "👑", name: "50 canciones", how: "Canta 50 canciones distintas" },
    Medal { id: "ciegas", icon: "🙈", name: "De memoria", how: "En «Letra a ciegas», acierta el 80 % de las frases ocultas" },
    Medal { id: "relevo", icon: "👥", name: "Relevo", how: "En «Pasa el micro», 5000 puntos o más" },
    Medal { id: "maraton", icon: "🏃", name: "Maratón", how: "Canta 5 canciones seguidas sin volver al menú" },
];

pub(super) fn medal(id: &str) -> Option<&'static Medal> {
    MEDALS.iter().find(|m| m.id == id)
}

#[derive(Default, Clone, PartialEq, Debug)]
struct PlayerMedals {
    /// as the player wrote it
    name: String,
    /// medal id → day won
    got: BTreeMap<String, String>,
    /// songs sung (artist + title keys)
    songs: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Medals {
    /// by name in lower case
    players: BTreeMap<String, PlayerMedals>,
    path: Option<PathBuf>,
}

fn who(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

impl Medals {
    pub fn load() -> Medals {
        let path = crate::config::data_dir().join("medallas_juego.json");
        let mut m = Medals::from_json(&std::fs::read_to_string(&path).unwrap_or_default());
        m.path = Some(path);
        m
    }

    fn from_json(text: &str) -> Medals {
        let mut players = BTreeMap::new();
        if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(text) {
            for v in list {
                let name = v.get("nombre").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if name.trim().is_empty() {
                    continue;
                }
                let mut p = PlayerMedals { name: name.clone(), ..Default::default() };
                if let Some(Value::Object(o)) = v.get("medallas") {
                    for (id, day) in o {
                        p.got.insert(id.clone(), day.as_str().unwrap_or("").to_string());
                    }
                }
                if let Some(Value::Array(s)) = v.get("canciones") {
                    p.songs = s.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
                }
                players.insert(who(&name), p);
            }
        }
        Medals { players, path: None }
    }

    fn to_json(&self) -> String {
        let list: Vec<Value> = self.players.values().map(|p| json!({ "nombre": p.name, "medallas": p.got, "canciones": p.songs })).collect();
        serde_json::to_string_pretty(&Value::Array(list)).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = &self.path {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, self.to_json());
        }
    }

    fn player(&mut self, name: &str) -> &mut PlayerMedals {
        let p = self.players.entry(who(name)).or_default();
        p.name = name.trim().to_string();
        p
    }

    /// Give a medal; true when it is new for that player.
    pub fn give(&mut self, name: &str, id: &str) -> bool {
        let day = super::stats::day_of(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
        let p = self.player(name);
        if p.got.contains_key(id) {
            return false;
        }
        p.got.insert(id.to_string(), day);
        true
    }

    /// A song was sung by this player: how many different songs they have sung now.
    pub fn sang(&mut self, name: &str, song: &str) -> usize {
        let p = self.player(name);
        p.songs.insert(song.to_string());
        p.songs.len()
    }

    /// Day a player won a medal, if they have it.
    pub fn won(&self, name: &str, id: &str) -> Option<&str> {
        self.players.get(&who(name)).and_then(|p| p.got.get(id)).map(std::string::String::as_str)
    }

    /// Everyone who has won something, as written, most medals first.
    pub fn names(&self) -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = self.players.values().filter(|p| !p.got.is_empty()).map(|p| (p.name.clone(), p.got.len())).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn medals_are_given_once_and_kept() {
        let mut m = Medals::default();
        assert!(m.give("Ana", "primera"));
        assert!(!m.give(" ana ", "primera"));
        assert!(m.give("Luis", "racha20"));
        assert_eq!(m.sang("Ana", "a\u{1f}b"), 1);
        assert_eq!(m.sang("ANA", "a\u{1f}b"), 1);
        assert_eq!(m.sang("Ana", "c\u{1f}d"), 2);
        let back = Medals::from_json(&m.to_json());
        assert_eq!(back.players, m.players);
        assert!(back.won("ana", "primera").is_some() && back.won("Ana", "racha20").is_none());
        assert_eq!(back.names().len(), 2);
        // every medal has its own id
        let ids: BTreeSet<&str> = MEDALS.iter().map(|m| m.id).collect();
        assert_eq!(ids.len(), MEDALS.len());
    }
}
