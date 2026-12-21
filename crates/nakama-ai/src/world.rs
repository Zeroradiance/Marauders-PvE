//! The GOAP world state is a bitset of atom ids (slice23 §4); planning is set
//! arithmetic over it. The game serializes it by walking words and grouping
//! consecutive set bits into runs (the twin serializer pair) — `runs()` ports
//! that. A version counter implements the dirty check that gates replanning
//! (`comp+0x4f0 != comp+0x51c` in the exe).

use crate::atoms::BRAIN_ATOMS;

/// Atom id registry: name → bit index, built from the `Brain_*` key table.
#[derive(Debug, Clone, Default)]
pub struct AtomTable {
    names: Vec<String>,
}

impl AtomTable {
    pub fn with_brain_atoms() -> Self {
        Self { names: BRAIN_ATOMS.iter().map(|s| s.to_string()).collect() }
    }

    /// The `Brain_*` vocabulary plus extra world-state keys (the `K_*`
    /// condition keys the pak catalog's `GoalFinishingConditions` carry), in
    /// stable order — brain atoms first, extras deduped after. The bridge feeds
    /// either vocabulary by name.
    pub fn with_extras(extra: &[String]) -> Self {
        let mut names: Vec<String> = BRAIN_ATOMS.iter().map(|s| s.to_string()).collect();
        for key in extra {
            if !names.contains(key) {
                names.push(key.clone());
            }
        }
        Self { names }
    }

    pub fn id(&self, name: &str) -> Option<u16> {
        self.names.iter().position(|n| n == name).map(|i| i as u16)
    }

    pub fn name(&self, id: u16) -> Option<&str> {
        self.names.get(id as usize).map(|s| s.as_str())
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// One serialized run (slice23 §4): consecutive atom ids grouped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEntry {
    pub atom: u16,
    pub count: u32,
}

#[derive(Debug, Clone, Default)]
pub struct WorldState {
    bits: Vec<u64>,
    version: u64,
}

impl WorldState {
    pub fn new(atom_count: usize) -> Self {
        Self { bits: vec![0; atom_count.div_ceil(64)], version: 0 }
    }

    pub fn set(&mut self, atom: u16) {
        let (word, bit) = (atom as usize / 64, atom as u64 % 64);
        if self.bits.get(word).copied().unwrap_or(0) & (1 << bit) == 0 {
            if let Some(w) = self.bits.get_mut(word) {
                *w |= 1 << bit;
            }
            self.version += 1;
        }
    }

    pub fn clear(&mut self, atom: u16) {
        let (word, bit) = (atom as usize / 64, atom as u64 % 64);
        if self.bits.get(word).copied().unwrap_or(0) & (1 << bit) != 0 {
            if let Some(w) = self.bits.get_mut(word) {
                *w &= !(1 << bit);
            }
            self.version += 1;
        }
    }

    pub fn contains(&self, atom: u16) -> bool {
        let (word, bit) = (atom as usize / 64, atom as u64 % 64);
        self.bits.get(word).copied().unwrap_or(0) & (1 << bit) != 0
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Clear all atoms in place, bumping the version so the dirty check
    /// replans — the exe's `ResetWorldState` mutator (slice23 §7.1).
    pub fn reset(&mut self) {
        for w in self.bits.iter_mut() {
            *w = 0;
        }
        self.version += 1;
    }

    /// Serialize set bits grouped into consecutive runs — the game's twin
    /// serializer walks words and emits one entry per run.
    pub fn runs(&self) -> Vec<RunEntry> {
        let mut out = Vec::new();
        let mut run_start: Option<u16> = None;
        let mut run_count: u32 = 0;
        // walk ids in order (bit order == id order), grouping consecutive runs
        let mut atom = 0u16;
        for word in &self.bits {
            for bit in 0..64 {
                if atom as usize >= self.bits.len() * 64 {
                    break;
                }
                if word & (1 << bit) != 0 {
                    match run_start {
                        Some(start) if start + run_count as u16 == atom => run_count += 1,
                        _ => {
                            if let Some(s) = run_start {
                                out.push(RunEntry { atom: s, count: run_count });
                            }
                            run_start = Some(atom);
                            run_count = 1;
                        }
                    }
                }
                atom += 1;
            }
        }
        if let Some(s) = run_start {
            out.push(RunEntry { atom: s, count: run_count });
        }
        out
    }

    /// Atoms in `desired` that are not satisfied in `current` — the goal
    /// regression's starting set (slice23 §3.3 phase A).
    pub fn unsatisfied(&self, desired: &Self) -> Vec<u16> {
        let mut out = Vec::new();
        for (word, bits) in desired.bits.iter().enumerate() {
            let mut w = *bits;
            while w != 0 {
                let bit = w.trailing_zeros();
                let atom = (word as u16) * 64 + bit as u16;
                if !self.contains(atom) {
                    out.push(atom);
                }
                w &= w - 1;
            }
        }
        out
    }
}