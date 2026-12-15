//! Match rules are selected once per seed. A replay never creates new history.
use std::collections::{HashMap, VecDeque};

pub const LIMIT: usize = 2048;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Fountain = 0,
    Anywhere = 1,
}
use Mode::*;
impl Mode {
    pub fn from_save(value: Option<&str>) -> Self {
        match value {
            None | Some("anywhere") => Anywhere,
            _ => Fountain,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Anywhere => "anywhere",
            Fountain => "fountain",
        }
    }
    pub fn parse(b: u8) -> Option<Self> {
        match b {
            0 => Some(Fountain),
            1 => Some(Anywhere),
            _ => None,
        }
    }
}
#[derive(Default)]
pub struct Rules {
    entries: HashMap<u64, Mode>,
    order: VecDeque<u64>,
    pub changed: bool,
}
impl Rules {
    pub fn decode(saved: &[u8]) -> Self {
        let mut rules = Rules::default();
        if saved.len() % 9 != 0 || saved.len() > LIMIT * 9 {
            return rules;
        }
        for row in saved.chunks_exact(9) {
            let seed = u64::from_le_bytes(row[..8].try_into().unwrap());
            let Some(mode) = Mode::parse(row[8]) else {
                return Self::default();
            };
            if seed == 0 || rules.entries.insert(seed, mode).is_some() {
                return Self::default();
            }
            rules.order.push_back(seed);
        }
        rules
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.order.len() * 9);
        for seed in &self.order {
            bytes.extend_from_slice(&seed.to_le_bytes());
            bytes.push(self.entries[seed] as u8);
        }
        bytes
    }
    pub fn lookup(&self, seed: u64) -> Mode {
        self.entries.get(&seed).copied().unwrap_or(Fountain)
    }
    pub fn start(&mut self, seed: u64, selected: Mode, replay: bool) -> Mode {
        if seed == 0 || replay || self.entries.contains_key(&seed) {
            return self.lookup(seed);
        }
        if self.order.len() >= LIMIT {
            if let Some(old) = self.order.pop_front() {
                self.entries.remove(&old);
            }
        }
        self.order.push_back(seed);
        self.entries.insert(seed, selected);
        self.changed = true;
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enabled_by_installation() {
        assert_eq!(Mode::from_save(None), Anywhere);
    }
    #[test]
    fn damaged_setting_is_safe() {
        assert_eq!(Mode::from_save(Some("bad")), Fountain);
    }
    #[test]
    fn settings_round_trip() {
        for m in [Anywhere, Fountain] {
            assert_eq!(Mode::from_save(Some(m.as_str())), m);
        }
    }
    #[test]
    fn same_match_cannot_change() {
        let mut r = Rules::default();
        r.start(42, Anywhere, false);
        assert_eq!(r.start(42, Fountain, false), Anywhere);
        assert_eq!(r.start(43, Fountain, false), Fountain);
    }
    #[test]
    fn unknown_replay_stays_vanilla() {
        let mut r = Rules::default();
        assert_eq!(r.start(99, Anywhere, true), Fountain);
        assert!(!r.changed);
        assert!(r.encode().is_empty());
    }
    #[test]
    fn reject_zero() {
        let mut r = Rules::default();
        assert_eq!(r.start(0, Anywhere, false), Fountain);
        assert!(!r.changed);
    }
    #[test]
    fn reload_both_modes() {
        let mut r = Rules::default();
        r.start(u64::MAX, Anywhere, false);
        r.start(2, Fountain, false);
        let mut b = Rules::decode(&r.encode());
        assert_eq!(b.start(2, Anywhere, true), Fountain);
        assert_eq!(b.start(u64::MAX, Fountain, true), Anywhere);
        assert_eq!(r.encode(), b.encode());
        assert!(!b.changed);
    }
    #[test]
    fn bounded() {
        let mut r = Rules::default();
        for n in 1..=LIMIT as u64 + 1 {
            r.start(n, Anywhere, false);
        }
        assert_eq!(r.lookup(1), Fountain);
        assert_eq!(r.lookup(2), Anywhere);
        assert_eq!(r.encode().len(), 9 * LIMIT);
    }
    #[test]
    fn corrupt_history_is_ignored() {
        let mut r = Rules::default();
        r.start(9, Anywhere, false);
        let mut b = r.encode();
        b.push(8);
        assert_eq!(Rules::decode(&b).lookup(9), Fountain);
        b.pop();
        b[8] = 5;
        assert_eq!(Rules::decode(&b).lookup(9), Fountain);
        assert!(Rules::decode(&[0; 9]).encode().is_empty());
    }
}
