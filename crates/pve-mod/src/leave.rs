//! Leaving a raid by the pause menu's Main Menu, then EXIT. The game warns that all items and gear are lost and
//! books a death, but never runs the inventory's death call the director listens for, so the stash handed the
//! gear back (seen in the game, 2026-12-25). This writes the same note a death does; the server does the rest.
use std::path::{Path, PathBuf};

use crate::game::Game;

pub const EXIT_BUTTON: &str =
    "BndEvt__MM_GenericSmallBtn01_1_K2Node_ComponentBoundEvent_13_GenericSmallBtnPressed__DelegateSignature";

#[derive(Default)]
pub struct Leave {
    /// Beside the save in play; none when the game is not on our backend.
    note: Option<PathBuf>,
}

impl Leave {
    /// `joiner` is a co-op joiner's own save folder (`PVE_BACKEND`), as in the director's `pvebackend.lua`.
    pub fn new(root: &Path, offline: bool, joiner: Option<String>) -> Leave {
        let folder = match joiner.filter(|dir| !dir.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => root.join("backend"),
        };
        Leave { note: offline.then(|| folder.join("ship_lost.txt")) }
    }

    pub fn pressed(&self, game: &Game) {
        let Some(note) = &self.note else { return };
        match std::fs::write(note, "") {
            Ok(()) => game.log("left the raid by the pause menu: what you brought in is lost"),
            Err(e) => game.log(&format!("left the raid: can't write {}: {e}", note.display())),
        }
    }
}
