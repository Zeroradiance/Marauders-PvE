// Marauders PvE options surface — contract logic for the Rust GUI port lane
// (theory c: external egui surface). The page writes the SAME files the mod's
// Lua already reads, mirroring third-party/gbe_overlay_page/marauders_options.cpp
// 1:1 so whichever door lands (egui window now, UE4SS popup if it ever surfaces),
// the page is the same contract:
//   config/raid_length.txt / gate_time.txt / female_share.txt : one line, one value
//   config/skip_intro.txt : presence = skip the splash
//   bridge/auto_raid.txt : one-shot flag, the mod consumes and removes it
//   config/ai_tuning.txt : "id=value" lines (deltas over the code defaults)
// The root is never hardcoded: the caller passes it (the launcher's own
// config/game_path.txt bridge, or the generated pveproject.lua's wine path).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const RAID_LENGTHS: &[&str] = &["default", "15", "30", "45", "60", "90", "120", "none"];
pub const GATE_TIMES: &[&str] = &["default", "instant", "5", "10", "15"];

pub struct OptionsPage {
    root: PathBuf,
}

impl OptionsPage {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write_line(&self, rel: &str, v: &str) -> io::Result<()> {
        if let Some(parent) = self.path(rel).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(self.path(rel), format!("{v}\n"))
    }

    fn read_line(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel))
            .map(|t| {
                t.lines()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(['\r', '\n'])
                    .to_string()
            })
            .unwrap_or_default()
    }

    fn file_exists(&self, rel: &str) -> bool {
        self.path(rel).is_file()
    }

    fn remove_file(&self, rel: &str) -> io::Result<()> {
        match fs::remove_file(self.path(rel)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn idx_of(list: &[&str], v: &str) -> usize {
        list.iter().position(|x| *x == v).unwrap_or(0)
    }

    // --- raid conditions ---

    pub fn raid_length_index(&self) -> usize {
        Self::idx_of(RAID_LENGTHS, &self.read_line("config/raid_length.txt"))
    }

    pub fn set_raid_length_index(&self, i: usize) -> io::Result<()> {
        self.write_line("config/raid_length.txt", RAID_LENGTHS[i.min(RAID_LENGTHS.len() - 1)])
    }

    pub fn gate_time_index(&self) -> usize {
        Self::idx_of(GATE_TIMES, &self.read_line("config/gate_time.txt"))
    }

    pub fn set_gate_time_index(&self, i: usize) -> io::Result<()> {
        self.write_line("config/gate_time.txt", GATE_TIMES[i.min(GATE_TIMES.len() - 1)])
    }

    pub fn female_share(&self) -> i32 {
        let v: i32 = self.read_line("config/female_share.txt").parse().unwrap_or(35);
        v.clamp(0, 100)
    }

    pub fn set_female_share(&self, v: i32) -> io::Result<()> {
        self.write_line("config/female_share.txt", &v.clamp(0, 100).to_string())
    }

    pub fn skip_intro(&self) -> bool {
        self.file_exists("config/skip_intro.txt")
    }

    pub fn set_skip_intro(&self, on: bool) -> io::Result<()> {
        if on {
            self.write_line("config/skip_intro.txt", "1")
        } else {
            self.remove_file("config/skip_intro.txt")
        }
    }

    pub fn arm_auto_raid(&self) -> io::Result<()> {
        self.write_line("bridge/auto_raid.txt", "1")
    }

    // --- AI tuning presets (schema-driven) ---

    fn schema(&self) -> serde_json::Value {
        fs::read_to_string(self.path("config/settings_schema.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(serde_json::Value::Object(serde_json::Map::new()))
    }

    pub fn preset_names(&self) -> Vec<String> {
        self.schema()["presets"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| p["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    // Applying a preset = writing its value map as id=value lines (truncates the
    // file, like the C++ page); the mod's load() lets saved ids override defaults.
    pub fn apply_preset(&self, name: &str) -> io::Result<()> {
        let mut out = String::new();
        if let Some(arr) = self.schema()["presets"].as_array() {
            for p in arr {
                if p["name"].as_str() != Some(name) {
                    continue;
                }
                if let Some(values) = p["values"].as_object() {
                    for (k, v) in values {
                        match v {
                            serde_json::Value::Number(n) => {
                                let f = n.as_f64().unwrap_or(0.0);
                                if f.fract() == 0.0 && f.abs() < 1e15 {
                                    out.push_str(&format!("{k}={}\n", f as i64));
                                } else {
                                    out.push_str(&format!("{k}={f}\n"));
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        self.write_line("config/ai_tuning.txt", out.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("pve-gui-test-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn raid_conditions_round_trip() {
        let root = tmp_root("raid");
        let page = OptionsPage::new(&root);
        // absent files read as the first entry / default share
        assert_eq!(page.raid_length_index(), 0);
        assert_eq!(page.gate_time_index(), 0);
        assert_eq!(page.female_share(), 35);

        page.set_raid_length_index(5).unwrap(); // "90"
        page.set_gate_time_index(2).unwrap(); // "5"
        page.set_female_share(70).unwrap();
        assert_eq!(page.raid_length_index(), 5);
        assert_eq!(page.gate_time_index(), 2);
        assert_eq!(page.female_share(), 70);
        assert_eq!(
            fs::read_to_string(root.join("config/raid_length.txt")).unwrap(),
            "90\n"
        );

        page.set_female_share(500).unwrap(); // clamped to 100
        assert_eq!(page.female_share(), 100);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn skip_intro_is_presence_based() {
        let root = tmp_root("skip");
        let page = OptionsPage::new(&root);
        assert!(!page.skip_intro());
        page.set_skip_intro(true).unwrap();
        assert!(page.skip_intro());
        page.set_skip_intro(false).unwrap();
        assert!(!page.skip_intro());
        assert!(!root.join("config/skip_intro.txt").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn arm_auto_raid_writes_one_shot_flag() {
        let root = tmp_root("autoraid");
        let page = OptionsPage::new(&root);
        page.arm_auto_raid().unwrap();
        assert_eq!(
            fs::read_to_string(root.join("bridge/auto_raid.txt")).unwrap(),
            "1\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn preset_apply_writes_id_value_lines_and_truncates() {
        let root = tmp_root("preset");
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(
            root.join("config/settings_schema.json"),
            r#"{"presets":[{"name":"Hard","values":{"Rivals:miss":0.1,"Rivals:sight":12000}},
                {"name":"Easy","values":{"Guards:miss":0.9}}]}"#,
        )
        .unwrap();
        // stale content must be replaced, not appended
        fs::write(root.join("config/ai_tuning.txt"), "old=id=999\n").unwrap();

        let page = OptionsPage::new(&root);
        assert_eq!(page.preset_names(), vec!["Hard".to_string(), "Easy".to_string()]);
        page.apply_preset("Hard").unwrap();
        let tuned = fs::read_to_string(root.join("config/ai_tuning.txt")).unwrap();
        assert!(tuned.contains("Rivals:miss=0.1\n"), "{tuned}");
        assert!(tuned.contains("Rivals:sight=12000\n"), "{tuned}");
        assert!(!tuned.contains("old"), "{tuned}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_schema_is_quiet() {
        let root = tmp_root("noschema");
        let page = OptionsPage::new(&root);
        assert!(page.preset_names().is_empty());
        page.apply_preset("nope").unwrap(); // empty write, no panic
        let _ = fs::remove_dir_all(&root);
    }
}