// subsystem_map.rs — full-exe RE subsystem inventory + coverage map.
// Enumerates EVERY subsystem surface (UE type metadata in the exe, pak-side
// asset-registry object paths, Blueprint function census, name census),
// classifies them, cross-references exe<->pak, and emits:
//   exe-re-specs/SUBSYSTEM-MAP.md   (human-readable coverage map)
//   exe-re-specs/subsystem_map.json (machine-readable)
// Rust, std-only, read-only. Usage: subsystem_map [work_dir]
//   work_dir defaults to ~/Projects/marauders
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

// Evidence lives in the repo, never /tmp (standing rule). Input is the UE type-metadata
// name dump from the slice16 pass.
const S16_REL: &str = "exe-re-specs/disasm/exe_s16.txt";

fn main() {
    let work = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/home/zeroradiance/Projects/marauders".to_string());
    let work = Path::new(&work);

    // ---------- 1. exe-side UTF-16 type metadata ----------
    // classes: ^[UA][A-Z][A-Za-z0-9_]{3,}$ ; members: [&]Owner::member
    let mut exe_classes: BTreeSet<String> = BTreeSet::new();
    let mut exe_members: HashMap<String, BTreeSet<String>> = HashMap::new(); // class -> members
    let s16_path = work.join(S16_REL);
    let s16 = fs::read_to_string(&s16_path).unwrap_or_else(|e| {
        eprintln!("error: cannot read {}: {}", s16_path.display(), e);
        std::process::exit(1);
    });
    for line in s16.lines() {
        let l = line.trim();
        if is_ue_class(l) {
            exe_classes.insert(l.to_string());
        } else if let Some((owner, member)) = split_member(l) {
            if is_ue_class(owner) {
                exe_members.entry(owner.to_string()).or_default().insert(member.to_string());
            }
        }
    }

    // ---------- 2. pak-side asset registry: /Script/Module.Class + /Game/ paths ----------
    let reg_dir = work.join("pak-extracted/media/asset_registry_out");
    let mut pak_script_classes: HashMap<String, BTreeSet<String>> = HashMap::new(); // module -> classes
    let mut pak_game_objects: BTreeSet<String> = BTreeSet::new();
    for f in ["manifest.json", "nonmap_records.json", "maps.json", "names.json", "deps_all.json"] {
        let p = reg_dir.join(f);
        if !p.is_file() {
            continue;
        }
        let txt = fs::read_to_string(&p).unwrap_or_default();
        for s in quoted_strings(&txt) {
            // UE object notation: Class'/Script/Module.Name' / BlueprintGeneratedClass'/Game/...'
            // — the path may be embedded mid-string, so find it, not prefix-match.
            if let Some(idx) = s.find("/Script/") {
                let rest = &s[idx + 8..];
                let end = rest.find('\'').unwrap_or(rest.len());
                let path = &rest[..end];
                if let Some(dot) = path.find('.') {
                    let module = &path[..dot];
                    let class = &path[dot + 1..];
                    if !module.is_empty() && !class.is_empty()
                        && class.chars().all(|c| c.is_alphanumeric() || c == '_') {
                        pak_script_classes.entry(module.to_string()).or_default().insert(class.to_string());
                    }
                }
            }
            if let Some(idx) = s.find("/Game/") {
                let rest = &s[idx..];
                let end = rest.find('\'').unwrap_or(rest.len());
                pak_game_objects.insert(rest[..end].to_string());
            }
        }
    }

    // ---------- 3. Blueprint function census (modding surface depth per package) ----------
    let mut bp_funcs_per_pkg: BTreeMap<String, usize> = BTreeMap::new();
    let fjson = work.join("pak-extracted/functions/functions_out/functions.jsonl");
    if fjson.is_file() {
        let txt = fs::read_to_string(&fjson).unwrap_or_default();
        for line in txt.lines() {
            let pkg = json_string_field(line, "package");
            if let Some(pkg) = pkg {
                *bp_funcs_per_pkg.entry(pkg).or_default() += 1;
            }
        }
    }

    // ---------- 4. name census (occurrence frequency) ----------
    let mut name_occ: HashMap<String, u64> = HashMap::new();
    let census = work.join("pak-extracted/names/names_out/names_census.jsonl");
    if census.is_file() {
        let txt = fs::read_to_string(&census).unwrap_or_default();
        for line in txt.lines() {
            if let (Some(n), Some(o)) = (json_string_field(line, "name"), json_u64_field(line, "occurrences")) {
                name_occ.insert(n, o);
            }
        }
    }

    // ---------- 5. classification ----------
    // Pak modules -> subsystem
    let module_bucket = |m: &str| -> String {
        match m {
            "RaidGame" => "GAME:RaidGame (gameplay)".to_string(),
            "SIGISPlugin" => "GAME:SIGISPlugin (backend plugin)".to_string(),
            "PgosWeaver" => "GAME:PgosWeaver (PGOS/launcher)".to_string(),
            "Engine" | "CoreUObject" => "ENGINE:Core".to_string(),
            "UMG" => "ENGINE:UMG (UI)".to_string(),
            "AIModule" => "ENGINE:AI".to_string(),
            "ApexDestruction" | "ControlRig" | "CoverGenerator" => "ENGINE:Physics/Destruction".to_string(),
            "Paper2D" | "MagicLeapARPin" => "ENGINE:Other plugins".to_string(),
            other => format!("PAK-OTHER:{other}"),
        }
    };
    // exe class -> subsystem (prefix rules; data-grounded)
    let class_bucket = |c: &str| -> String {
        let u = c.strip_prefix('U').unwrap_or(c);
        let a = c.strip_prefix('A').unwrap_or(c);
        let _ = u;
        let _ = a;
        if c.starts_with("ARaid") || c.starts_with("URaid") {
            "GAME:RaidGame (gameplay)".to_string()
        } else if c.contains("SIGIS") || c.contains("SigNak") {
            "GAME:SIGISPlugin (backend plugin)".to_string()
        } else if c.contains("Pgos") || c.contains("PGOS") || c.contains("PgosClient") {
            "GAME:PgosWeaver (PGOS/launcher)".to_string()
        } else if c.contains("Ability") || c.starts_with("UGSA") {
            "ENGINE:GAS/AbilitySystem".to_string()
        } else if c.contains("BTTask") || c.contains("BTDecorator") || c.contains("Blackboard")
            || c.contains("EnvQuery") || c.contains("AISense") || c.contains("AIController")
            || c.contains("GOAP") || c.contains("Navigation") || c.contains("NavArea")
            || c.contains("PathFollowing") || c.contains("BehaviourTree") {
            "ENGINE:AI/Navigation".to_string()
        } else if c.contains("Widget") || c.contains("HUD") || c.contains("Slate") || c.contains("UMG")
            || c.contains("Menu") || c.contains("Button") || c.contains("Text") {
            "ENGINE:UMG (UI)".to_string()
        } else if c.contains("Material") || c.contains("Niagara") || c.contains("Particle") {
            "ENGINE:Rendering/Materials/FX".to_string()
        } else if c.contains("Sound") || c.contains("Audio") {
            "ENGINE:Audio".to_string()
        } else if c.contains("Replication") || c.contains("RepNotify") || c.contains("NetMode") {
            "ENGINE:Replication".to_string()
        } else if c.contains("Sentry") || c.contains("Turret") || c.contains("Turrent") {
            "GAME:Turrets/Sentries".to_string()
        } else if c.contains("Weapon") || c.contains("Gun") || c.contains("Ammo") || c.contains("Grenade") {
            "GAME:Weapons/Ammo".to_string()
        } else if c.contains("Loot") || c.contains("Pickup") || c.contains("Inventory") || c.contains("Item") {
            "GAME:Loot/Inventory".to_string()
        } else if c.starts_with("A") && c.len() > 2 && c[1..].chars().next().map(|ch| ch.is_uppercase()).unwrap_or(false) {
            "GAME:OTHER (A* actors)".to_string()
        } else if c.starts_with("U") && c.len() > 2 && c[1..].chars().next().map(|ch| ch.is_uppercase()).unwrap_or(false) {
            "ENGINE:OTHER (U* objects)".to_string()
        } else {
            "UNCLASSIFIED".to_string()
        }
    };

    // aggregate: bucket -> {exe_classes, pak_classes(modules), bp_funcs, crossref}
    let mut buckets: BTreeMap<String, Bucket> = BTreeMap::new();
    let mut crossref: BTreeSet<String> = BTreeSet::new(); // classes in BOTH exe and pak
    for c in &exe_classes {
        let b = class_bucket(c);
        let e = buckets.entry(b).or_default();
        e.exe_classes.insert(c.clone());
    }
    for (module, classes) in &pak_script_classes {
        let b = module_bucket(module);
        let e = buckets.entry(b).or_default();
        e.pak_modules.insert(module.clone());
        e.pak_classes.insert(module.clone(), classes.clone());
        for c in classes {
            // pak object notation drops the U/A prefix: match both ways
            if exe_classes.contains(c)
                || exe_classes.contains(&format!("U{}", c))
                || exe_classes.contains(&format!("A{}", c)) {
                crossref.insert(c.clone());
            }
        }
    }
    for (pkg, n) in &bp_funcs_per_pkg {
        let top = pkg.split('/').next().unwrap_or(pkg).to_string();
        let b = module_bucket(&top);
        buckets.entry(b).or_default().bp_funcs += *n;
    }

    // deep-RE status per subsystem.
    // Refreshed by the T6 consolidation pass (slice29, 2026-12-20): the GAME: buckets were
    // marked "PENDING (modding priority)" but the gameplay pillars slice20-24 have since
    // deep-RE'd them, and slice15 triage resolved the Sentry/Turret + Loot buckets. The
    // per-bucket strings below reflect that real state; slice29 is the authoritative
    // narrative, this column is the at-a-glance mirror.
    for (name, b) in buckets.iter_mut() {
        b.status = if name.contains("SIGISPlugin") {
            "DONE (disasm-verified, DISASM-EVIDENCE §1-§8)"
        } else if name.contains("PgosWeaver") || name.contains("PGOS") {
            "PARTIAL (t17os auth traced slice16; pgos_client.dll C recovered T1; Pgos* names mapped slice28)"
        } else if name.contains("RaidGame") {
            "DEEP-RE COMPLETE (slice20-24: lifecycle, replication, combat, AI, callgraph sweep)"
        } else if name.contains("Turrets/Sentries") {
            "TRIAGED (slice15: Sentry.io telemetry classes, not gameplay turrets)"
        } else if name.contains("Loot/Inventory") {
            "TRIAGED (slice15: 1 editor class; loot logic is pak BP + Raid* natives, slice20-23)"
        } else if name.starts_with("GAME:") {
            "COVERED (callgraph sweep slice24; game-logic downward closure 0 gaps, slice26 §7a)"
        } else if name.starts_with("ENGINE:") {
            "CATALOGED (engine-side; family-characterized slice26 §7b, decompile on demand)"
        } else {
            "CATALOGED"
        };
    }

    // ---------- 6. emit ----------
    let out_dir = work.join("exe-re-specs");
    fs::create_dir_all(&out_dir).ok();

    // JSON
    let n_member_names: usize = exe_members.values().map(|v| v.len()).sum();
    let n_pak_classes: usize = pak_script_classes.values().map(|v| v.len()).sum();
    let n_bp_funcs: usize = bp_funcs_per_pkg.values().sum();
    let mut j = String::from("{\n  \"generated\": \"subsystem_map.rs\",\n  \"sources\": {\n");
    j.push_str(&format!("    \"exe_s16\": \"{}\",\n", s16_path.display()));
    j.push_str(&format!("    \"asset_registry\": \"{}\",\n", reg_dir.display()));
    j.push_str(&format!("    \"blueprint_functions\": \"{}\",\n", fjson.display()));
    j.push_str(&format!("    \"name_census\": \"{}\"\n  }},\n", census.display()));
    j.push_str("  \"totals\": {\n");
    j.push_str(&format!("    \"exe_ue_classes\": {},\n", exe_classes.len()));
    j.push_str(&format!("    \"exe_member_names\": {},\n", n_member_names));
    j.push_str(&format!("    \"pak_script_classes\": {},\n", n_pak_classes));
    j.push_str(&format!("    \"pak_game_objects\": {},\n", pak_game_objects.len()));
    j.push_str(&format!("    \"blueprint_functions\": {},\n", n_bp_funcs));
    j.push_str(&format!("    \"exe_pak_crossref_classes\": {}\n  }},\n", crossref.len()));
    j.push_str("  \"buckets\": {\n");
    let mut first = true;
    for (name, b) in &buckets {
        if !first { j.push_str(",\n"); }
        first = false;
        j.push_str(&format!("    {}: {{\n", jstr(name)));
        j.push_str(&format!("      exe_classes: {},\n", b.exe_classes.len()));
        j.push_str(&format!("      pak_modules: [{}],\n", b.pak_modules.iter().map(|m| jstr(m)).collect::<Vec<_>>().join(", ")));
        j.push_str(&format!("      blueprint_functions: {},\n", b.bp_funcs));
        j.push_str(&format!("      status: \"{}\",\n", b.status));
        j.push_str(&format!("      exe_class_sample: [{}]\n    }}", b.exe_classes.iter().take(12).map(|c| jstr(c)).collect::<Vec<_>>().join(", ")));
    }
    j.push_str("\n  }\n}\n");
    fs::write(out_dir.join("subsystem_map.json"), &j).unwrap();

    // Markdown coverage map
    let mut md = String::new();
    md.push_str("# Marauders — Full-Exe RE Subsystem Coverage Map\n\n");
    md.push_str("_Generated by `scripts/subsystem_map.rs` (read-only). Every subsystem surface in the exe + paks is enumerated here; nothing is silently skipped. Status column = deep-RE state._\n\n");
    md.push_str("## Totals\n\n");
    md.push_str(&format!("- exe UE classes (UTF-16 type metadata): **{}**\n", exe_classes.len()));
    md.push_str(&format!("- exe member/delegate names: **{}**\n", n_member_names));
    md.push_str(&format!("- pak `/Script/` classes: **{}** across {} modules\n", n_pak_classes, pak_script_classes.len()));
    md.push_str(&format!("- pak `/Game/` object paths: **{}**\n", pak_game_objects.len()));
    md.push_str(&format!("- Blueprint functions (pak bytecode): **{}**\n", n_bp_funcs));
    md.push_str(&format!("- exe∩pak cross-referenced classes: **{}**\n\n", crossref.len()));

    md.push_str("## Subsystems\n\n");
    md.push_str("| Subsystem | exe classes | pak modules | BP funcs | Deep-RE status |\n");
    md.push_str("|---|---|---|---|---|\n");
    for (name, b) in &buckets {
        md.push_str(&format!("| {} | {} | {} | {} | {} |\n",
            name, b.exe_classes.len(),
            if b.pak_modules.is_empty() { "-".into() } else { b.pak_modules.iter().cloned().collect::<Vec<_>>().join(", ") },
            b.bp_funcs, b.status));
    }

    md.push_str("\n## Per-subsystem detail\n");
    for (name, b) in &buckets {
        md.push_str(&format!("\n### {}\n\n", name));
        md.push_str(&format!("- **Status:** {}\n", b.status));
        if !b.exe_classes.is_empty() {
            md.push_str(&format!("- **exe classes ({}, showing up to 40):**\n", b.exe_classes.len()));
            for c in b.exe_classes.iter().take(40) {
                let mem = exe_members.get(c).map(|m| m.len()).unwrap_or(0);
                md.push_str(&format!("  - `{}`{}", c, if mem > 0 { format!(" (+{} member names)", mem) } else { String::new() }));
                md.push('\n');
            }
            if b.exe_classes.len() > 40 { md.push_str(&format!("  - … +{} more\n", b.exe_classes.len() - 40)); }
        }
        for (module, classes) in &b.pak_classes {
            md.push_str(&format!("- **pak module `{}`: {} classes** — showing up to 20:\n", module, classes.len()));
            for c in classes.iter().take(20) {
                let x = if crossref.contains(c) { " [exe∩pak]" } else { "" };
                md.push_str(&format!("  - `{}`{}\n", c, x));
            }
            if classes.len() > 20 { md.push_str(&format!("  - … +{} more\n", classes.len() - 20)); }
        }
    }

    md.push_str("\n## RE status legend\n\n");
    md.push_str("- **DONE (disasm-verified):** network/backend surface — DISASM-EVIDENCE.md §1–§8 (dispatch tables, 6 backend services, creds, join-bounce gate, SIGIS REST, media, NO_HANDLER).\n");
    md.push_str("- **DEEP-RE COMPLETE / COVERED:** game-logic pillars done at spec depth — slice20 (RaidGame lifecycle), slice21 (replication), slice22 (combat), slice23 (AI), slice24 (callgraph sweep); slice26 §7a: game coverage complete, 0 downward gaps.\n");
    md.push_str("- **TRIAGED:** bucket label was a prefix-rule artifact — slice15 triage resolved what the classes actually are (Sentry.io telemetry, editor-only loot class).\n");
    md.push_str("- **PARTIAL:** surface traced but not exhaustively decomposed; recovery path recorded in slice29.\n");
    md.push_str("- **CATALOGED:** engine-side classes — family-characterized (slice26 §7b); individually decompilable on demand from the 99.99%-covered saved-C DB.\n");

    fs::write(out_dir.join("SUBSYSTEM-MAP.md"), &md).unwrap();

    println!("exe UE classes: {} | member names: {}", exe_classes.len(), exe_members.values().map(|v| v.len()).sum::<usize>());
    println!("pak /Script classes: {} ({} modules) | /Game objects: {} | BP funcs: {}",
        pak_script_classes.values().map(|v| v.len()).sum::<usize>(), pak_script_classes.len(),
        pak_game_objects.len(), bp_funcs_per_pkg.values().sum::<usize>());
    println!("exe∩pak crossref: {}", crossref.len());
    println!("buckets: {}", buckets.len());
    println!("WROTE {}\n      {}", out_dir.join("SUBSYSTEM-MAP.md").display(), out_dir.join("subsystem_map.json").display());
}

#[derive(Default)]
struct Bucket {
    exe_classes: BTreeSet<String>,
    pak_modules: BTreeSet<String>,
    pak_classes: HashMap<String, BTreeSet<String>>,
    bp_funcs: usize,
    status: &'static str,
}

impl Bucket {
    fn new() -> Self { Self::default() }
}

// status assignment happens after bucket build (see fixup below) — default PENDING
fn is_ue_class(l: &str) -> bool {
    let b = l.as_bytes();
    if b.len() < 5 { return false; }
    if b[0] != b'U' && b[0] != b'A' { return false; }
    if !b[1].is_ascii_uppercase() { return false; }
    b[2..].iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

fn split_member(l: &str) -> Option<(&str, &str)> {
    let l = l.strip_prefix('&').unwrap_or(l);
    let idx = l.find("::")?;
    Some((&l[..idx], &l[idx + 2..]))
}

/// Scan a JSON-ish text for all double-quoted strings (handles \" escapes).
fn quoted_strings(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'"' {
            let mut j = i + 1;
            let mut cur = String::new();
            while j < b.len() {
                match b[j] {
                    b'\\' if j + 1 < b.len() => { cur.push(b[j + 1] as char); j += 2; }
                    b'"' => break,
                    c => { cur.push(c as char); j += 1; }
                }
            }
            out.push(cur);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// Extract a "key":"value" string field from a JSONL line.
fn json_string_field(line: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\":\"", key);
    let start = line.find(&pat)? + pat.len();
    let mut out = String::new();
    for c in line[start..].chars() {
        if c == '\\' { continue; }
        if c == '"' { break; }
        out.push(c);
    }
    Some(out)
}

fn json_u64_field(line: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{}\":", key);
    let start = line.find(&pat)? + pat.len();
    let rest = &line[start..];
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn jstr(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}