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

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub mod report;
pub mod saves;
pub mod update;

pub const RAID_LENGTHS: &[&str] = &["default", "15", "30", "45", "60", "90", "120", "none"];
pub const GATE_TIMES: &[&str] = &["default", "instant", "5", "10", "15"];

/// Which copy of the game a process belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameCopy {
    Main,
    Second,
}

/// From a process's command line and environment: the second copy's save folder is one of backend/joiners.
pub fn game_copy(cmdline: &[u8], environ: &[u8]) -> Option<GameCopy> {
    let has = |all: &[u8], part: &[u8]| all.windows(part.len()).any(|w| w == part);
    if !has(cmdline, b"RaidGame-Win64-Shipping") {
        return None;
    }
    let second = environ.split(|b| *b == 0).any(|v| v.starts_with(b"PVE_BACKEND=") && has(v, b"backend/joiners/"));
    Some(if second { GameCopy::Second } else { GameCopy::Main })
}

/// Whether your own game, not only the second copy, is running.
pub fn main_game_running() -> bool {
    let Ok(all) = fs::read_dir("/proc") else { return false };
    all.flatten().any(|e| {
        let read = |name: &str| fs::read(e.path().join(name)).unwrap_or_default();
        game_copy(&read("cmdline"), &read("environ")) == Some(GameCopy::Main)
    })
}

/// The game folder that is actually played, where the logs and crash dumps land: the launcher's own
/// copy once there is one, else the Steam install.
pub fn played_game(root: &Path) -> Option<PathBuf> {
    ["config/game_copy.txt", "config/game_path.txt"].iter().find_map(|file| {
        let text = fs::read_to_string(root.join(file)).ok()?;
        let line = text.lines().next()?.trim();
        (!line.is_empty()).then(|| PathBuf::from(line))
    })
}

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

    // --- schema-driven settings (the F10 menu's rows), same files and same
    // semantics as launcher/settings.py: ai_tuning.txt carries only the values
    // that differ from the schema's defaults, clamped to each row's range+step;
    // ids the schema doesn't know are kept as they were. ---

    pub fn tabs(&self) -> Vec<Tab> {
        serde_json::from_value(self.schema()["tabs"].clone()).unwrap_or_default()
    }

    pub fn values(&self) -> BTreeMap<String, f64> {
        let mut out = BTreeMap::new();
        if let Ok(text) = fs::read_to_string(self.path("config/ai_tuning.txt")) {
            for line in text.lines() {
                let (k, v) = match line.split_once('=') {
                    Some((k, v)) => (k.trim(), v.trim()),
                    None => (line.trim(), ""),
                };
                if !k.is_empty() {
                    if let Ok(v) = v.parse::<f64>() {
                        out.insert(k.to_string(), v);
                    }
                }
            }
        }
        out
    }

    pub fn write_values(&self, values: &BTreeMap<String, f64>) -> io::Result<()> {
        let tabs = self.tabs();
        let mut out = String::new();
        for (k, v) in values {
            let row = tabs.iter().flat_map(|t| &t.rows).find(|r| &r.id == k);
            match row {
                None => out.push_str(&format!("{k}={}\n", fmt_value(*v))),
                Some(r) => {
                    if (*v - r.default).abs() < same_eps(r) {
                        continue; // equals the default: the file only carries deltas
                    }
                    out.push_str(&format!("{}={}\n", k, fmt_value(snap(r, *v))));
                }
            }
        }
        self.write_line("config/ai_tuning.txt", out.trim_end())
    }

    pub fn set_value(&self, id: &str, v: f64) -> io::Result<()> {
        let mut values = self.values();
        values.insert(id.to_string(), v);
        self.write_values(&values)
    }

    pub fn changed_count(&self, values: &BTreeMap<String, f64>) -> usize {
        let tabs = self.tabs();
        tabs.iter()
            .flat_map(|t| &t.rows)
            .filter(|r| {
                values
                    .get(&r.id)
                    .map(|v| (*v - r.default).abs() >= same_eps(r))
                    .unwrap_or(false)
            })
            .count()
    }

    // --- your own presets (config/ai_presets.txt, the F10 "Saved setups" file) ---

    pub fn user_presets(&self) -> Vec<Preset> {
        let mut out: Vec<Preset> = Vec::new();
        let mut cur: Option<Preset> = None;
        if let Ok(text) = fs::read_to_string(self.path("config/ai_presets.txt")) {
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with('[') && line.ends_with(']') && line.len() > 2 {
                    if let Some(p) = cur.take() {
                        out.push(p);
                    }
                    cur = Some(Preset {
                        name: line[1..line.len() - 1].to_string(),
                        values: BTreeMap::new(),
                    });
                } else if let Some(p) = cur.as_mut() {
                    if !line.starts_with('#') {
                        if let Some((k, v)) = line.split_once('=') {
                            if let Ok(v) = v.trim().parse::<f64>() {
                                p.values.insert(k.trim().to_string(), v);
                            }
                        }
                    }
                }
            }
        }
        if let Some(p) = cur {
            out.push(p);
        }
        out
    }

    pub fn save_user_preset(
        &self,
        name: &str,
        values: &BTreeMap<String, f64>,
    ) -> io::Result<()> {
        let name = clean_name(name);
        let mut presets = self.user_presets();
        match presets.iter_mut().find(|p| p.name == name) {
            Some(p) => p.values = values.clone(),
            None => presets.push(Preset {
                name,
                values: values.clone(),
            }),
        }
        let mut out = String::new();
        for p in &presets {
            out.push_str(&format!("[{}]\n", p.name));
            for (k, v) in &p.values {
                out.push_str(&format!("{k}={}\n", fmt_value(*v)));
            }
        }
        self.write_line("config/ai_presets.txt", out.trim_end())
    }
}

#[derive(serde::Deserialize, Clone, Debug)]
pub struct Row {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub min: f64,
    pub max: f64,
    #[serde(default)]
    pub step: f64,
    pub default: f64,
    #[serde(default)]
    pub help: String,
}

#[derive(serde::Deserialize, Clone, Debug)]
pub struct Tab {
    pub name: String,
    #[serde(default)]
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug)]
pub struct Preset {
    pub name: String,
    pub values: BTreeMap<String, f64>,
}

pub fn clean_name(name: &str) -> String {
    let cleaned = name.replace('[', "(").replace(']', ")");
    let joined: Vec<&str> = cleaned.split_whitespace().collect();
    joined.join(" ").chars().take(40).collect()
}

fn snap(row: &Row, v: f64) -> f64 {
    let mut v = v.clamp(row.min, row.max);
    if row.step > 0.0 {
        v = row.min + ((v - row.min) / row.step).round() * row.step;
        v = v.clamp(row.min, row.max);
    }
    (v * 1e4).round() / 1e4
}

fn same_eps(row: &Row) -> f64 {
    row.step.max(1e-9) / 2.0
}

fn fmt_value(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn logs_come_from_the_launchers_copy_once_there_is_one() {
        let root = std::env::temp_dir().join(format!("pve-gui-played-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("config")).unwrap();
        assert_eq!(super::played_game(&root), None);
        std::fs::write(root.join("config/game_path.txt"), "/steam/game\n").unwrap();
        assert_eq!(super::played_game(&root), Some("/steam/game".into()));
        std::fs::write(root.join("config/game_copy.txt"), "/our/copy\n").unwrap();
        assert_eq!(super::played_game(&root), Some("/our/copy".into()));
    }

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

    fn schema_root(tag: &str) -> PathBuf {
        let root = tmp_root(tag);
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(
            root.join("config/settings_schema.json"),
            r#"{"tabs":[{"name":"Senses","rows":[
                {"id":"S:range","label":"range","min":100,"max":1000,"step":50,"default":500,"help":""},
                {"id":"S:flag","label":"flag","min":0,"max":1,"step":1,"default":1,"help":""}]}]}"#,
        )
        .unwrap();
        root
    }

    #[test]
    fn values_write_deltas_only_clamped_and_snapped() {
        let root = schema_root("vals");
        let page = OptionsPage::new(&root);
        let mut values = std::collections::BTreeMap::new();
        values.insert("S:range".to_string(), 730.0); // not on the step grid
        values.insert("S:flag".to_string(), 1.0); // equals default: dropped
        values.insert("S:miss".to_string(), 0.5); // unknown id: kept
        page.write_values(&values).unwrap();
        let tuned = fs::read_to_string(root.join("config/ai_tuning.txt")).unwrap();
        assert!(tuned.contains("S:range=750\n"), "{tuned}"); // snapped to the 50 grid
        assert!(!tuned.contains("S:flag"), "{tuned}");
        assert!(tuned.contains("S:miss=0.5\n"), "{tuned}");
        assert_eq!(page.changed_count(&page.values()), 1); // only the range counts
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn set_value_clamps_out_of_range() {
        let root = schema_root("setv");
        let page = OptionsPage::new(&root);
        page.set_value("S:range", 99999.0).unwrap();
        let tuned = fs::read_to_string(root.join("config/ai_tuning.txt")).unwrap();
        assert!(tuned.contains("S:range=1000\n"), "{tuned}");
        page.set_value("S:flag", 0.0).unwrap();
        assert!(fs::read_to_string(root.join("config/ai_tuning.txt"))
            .unwrap()
            .contains("S:flag=0\n"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn shipped_schema_parses_into_tabs_and_rows() {
        // The repo's own settings_schema.json (written by the mod, read by the
        // launcher's settings.py) must parse into the editor's tabs/rows.
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let page = OptionsPage::new(root);
        let tabs = page.tabs();
        assert!(tabs.len() >= 10, "expected the mod's tabs, got {}", tabs.len());
        let rows: usize = tabs.iter().map(|t| t.rows.len()).sum();
        assert!(rows > 100, "expected the mod's rows, got {rows}");
        assert!(tabs.iter().any(|t| t.name == "How many"));
    }

    #[test]
    fn user_presets_round_trip_and_clean_names() {
        let root = tmp_root("ups");
        let page = OptionsPage::new(&root);
        let mut values = std::collections::BTreeMap::new();
        values.insert("S:miss".to_string(), 0.9);
        page.save_user_preset("  my  [tune]  ", &values).unwrap();
        assert_eq!(clean_name("  my  [tune]  "), "my (tune)");
        let ups = page.user_presets();
        assert_eq!(ups.len(), 1);
        assert_eq!(ups[0].name, "my (tune)");
        assert_eq!(ups[0].values["S:miss"], 0.9);
        // saving the same cleaned name replaces, not appends
        values.insert("S:miss".to_string(), 0.1);
        page.save_user_preset("my (tune)", &values).unwrap();
        let ups = page.user_presets();
        assert_eq!(ups.len(), 1);
        assert_eq!(ups[0].values["S:miss"], 0.1);
        let _ = fs::remove_dir_all(&root);
    }
}
#[cfg(test)]
mod copy_tests {
    use super::*;

    #[test]
    fn the_second_copy_is_not_the_main_game() {
        let exe = b"S:\\game\\RaidGame-Win64-Shipping.exe\0-nosplash\0";
        let main = b"HOME=/h\0PVE_BACKEND=Z:/p/Marauders-PvE/backend/\0";
        let second = b"HOME=/h\0PVE_BACKEND=Z:/p/Marauders-PvE/backend/joiners/2/\0";
        assert_eq!(game_copy(exe, main), Some(GameCopy::Main));
        assert_eq!(game_copy(exe, second), Some(GameCopy::Second));
        // a game started some other way counts as the main one
        assert_eq!(game_copy(exe, b"HOME=/h\0"), Some(GameCopy::Main));
        assert_eq!(game_copy(b"/usr/bin/bash\0", second), None);
    }
}
