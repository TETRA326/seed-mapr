//! Loading of worldgen data from the bundled vanilla data, mod jars and datapacks.
//!
//! Every source is flattened into layers (lowest priority first). A layer is one pack root
//! (`data/...`) or an enabled overlay directory of it. The registry keeps the highest-priority
//! version of every file and merges tags the way the game does.

use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

pub const PACK_FORMAT_1_21_1: i64 = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loader {
    Vanilla,
    NeoForge,
    Fabric,
}

/// Everything the condition system can ask about.
#[derive(Clone, Debug, Default)]
pub struct CondEnv {
    pub mods: HashSet<String>,
    pub flags: HashMap<String, bool>,
}

#[derive(Default)]
pub struct Registry {
    files: HashMap<(String, String), Value>,
    tag_layers: HashMap<(String, String), Vec<Value>>,
    pub mods: HashSet<String>,
    pub loader: Option<Loader>,
    pub sources: Vec<String>,
    pub warnings: Vec<String>,
}

/// A raw file inside a pack: path relative to the pack root, and its bytes.
type RawFiles = BTreeMap<String, Vec<u8>>;

pub struct Source {
    pub name: String,
    files: RawFiles,
}

fn read_zip<R: Read + Seek>(r: R, keep: impl Fn(&str) -> bool) -> Result<RawFiles> {
    let mut z = zip::ZipArchive::new(r)?;
    let mut out = RawFiles::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        if !keep(&name) {
            continue;
        }
        let mut buf = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut buf)?;
        out.insert(name, buf);
    }
    Ok(out)
}

/// Only worldgen-relevant files are read from jars, which keeps loading fast.
fn interesting(path: &str) -> bool {
    if path.ends_with("pack.mcmeta")
        || path == "META-INF/neoforge.mods.toml"
        || path == "META-INF/mods.toml"
        || path == "fabric.mod.json"
    {
        return true;
    }
    if !path.ends_with(".json") {
        return false;
    }
    if path.contains("/template_pool/")
        || path.contains("/processor_list/")
        || path.contains("/configured_feature/")
        || path.contains("/placed_feature/")
        || path.contains("/configured_carver/")
    {
        return false;
    }
    // data/<ns>/<registry...>, possibly under an overlay or nested pack
    path.contains("/worldgen/")
        || path.contains("/dimension/")
        || path.contains("/dimension_type/")
        || path.contains("/tags/worldgen/")
        || path.contains("/lithostitched/worldgen_modifier/")
}

impl Source {
    pub fn from_zip_bytes(name: &str, bytes: &[u8]) -> Result<Self> {
        Ok(Self {
            name: name.into(),
            files: read_zip(Cursor::new(bytes), interesting)?,
        })
    }
    pub fn from_zip_path(p: &Path) -> Result<Self> {
        let f = std::fs::File::open(p).with_context(|| format!("open {}", p.display()))?;
        let files = read_zip(std::io::BufReader::new(f), interesting)
            .with_context(|| format!("read {}", p.display()))?;
        Ok(Self {
            name: p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            files,
        })
    }
    pub fn from_dir(p: &Path) -> Result<Self> {
        let mut files = RawFiles::new();
        fn walk(base: &Path, d: &Path, out: &mut RawFiles) -> Result<()> {
            for e in std::fs::read_dir(d)? {
                let e = e?;
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, out)?;
                } else {
                    let rel = p
                        .strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    if interesting(&rel) {
                        out.insert(rel, std::fs::read(&p)?);
                    }
                }
            }
            Ok(())
        }
        walk(p, p, &mut files)?;
        Ok(Self {
            name: p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            files,
        })
    }

    /// Mod ids declared by this jar.
    pub fn mod_ids(&self) -> Vec<String> {
        let mut ids = vec![];
        for key in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
            if let Some(b) = self.files.get(key) {
                let s = String::from_utf8_lossy(b);
                for line in s.lines() {
                    let l = line.trim();
                    if let Some(rest) = l.strip_prefix("modId") {
                        if let Some(v) = rest.split('"').nth(1) {
                            ids.push(v.to_string());
                        }
                    }
                }
            }
        }
        if let Some(b) = self.files.get("fabric.mod.json") {
            if let Ok(v) = serde_json::from_slice::<Value>(b) {
                if let Some(id) = v.get("id").and_then(|i| i.as_str()) {
                    ids.push(id.to_string());
                }
            }
        }
        ids
    }

    pub fn loader_hint(&self) -> Option<Loader> {
        if self.files.contains_key("META-INF/neoforge.mods.toml") {
            Some(Loader::NeoForge)
        } else if self.files.contains_key("fabric.mod.json") {
            Some(Loader::Fabric)
        } else {
            None
        }
    }

    /// Pack roots inside this source: "" for the jar/pack itself plus nested built-in packs
    /// (`resourcepacks/<name>/` that contain data).
    fn pack_roots(&self) -> Vec<String> {
        let mut roots: Vec<String> = vec![];
        if self.files.keys().any(|k| k.starts_with("data/"))
            || self.files.contains_key("pack.mcmeta")
        {
            roots.push(String::new());
        }
        let mut nested: HashSet<String> = HashSet::new();
        for k in self.files.keys() {
            if let Some(rest) = k.strip_prefix("resourcepacks/") {
                if let Some((name, tail)) = rest.split_once('/') {
                    if tail.starts_with("data/") || tail.contains("/data/") || tail == "pack.mcmeta"
                    {
                        nested.insert(format!("resourcepacks/{name}/"));
                    }
                }
            }
        }
        let mut n: Vec<_> = nested.into_iter().collect();
        n.sort();
        roots.extend(n);
        roots
    }
}

pub fn format_matches(v: &Value, fmt: i64) -> bool {
    match v {
        Value::Number(n) => n.as_i64() == Some(fmt),
        Value::Array(a) if a.len() == 2 => {
            let lo = a[0].as_i64().unwrap_or(i64::MIN);
            let hi = a[1].as_i64().unwrap_or(i64::MAX);
            lo <= fmt && fmt <= hi
        }
        Value::Object(o) => {
            let lo = o
                .get("min_inclusive")
                .and_then(|x| x.as_i64())
                .unwrap_or(i64::MIN);
            let hi = o
                .get("max_inclusive")
                .and_then(|x| x.as_i64())
                .unwrap_or(i64::MAX);
            lo <= fmt && fmt <= hi
        }
        _ => true,
    }
}

impl CondEnv {
    /// Evaluates one neoforge / fabric / mod condition object.
    pub fn eval(&self, c: &Value) -> bool {
        let t = c
            .get("type")
            .or_else(|| c.get("condition"))
            .and_then(|t| t.as_str())
            .unwrap_or("");
        match t {
            "neoforge:mod_loaded" | "forge:mod_loaded" => c
                .get("modid")
                .and_then(|m| m.as_str())
                .map(|m| self.mods.contains(m))
                .unwrap_or(false),
            "fabric:all_mods_loaded" => c
                .get("values")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .all(|m| m.as_str().map(|m| self.mods.contains(m)).unwrap_or(false))
                })
                .unwrap_or(true),
            "fabric:any_mods_loaded" => c
                .get("values")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .any(|m| m.as_str().map(|m| self.mods.contains(m)).unwrap_or(false))
                })
                .unwrap_or(false),
            "neoforge:not" | "forge:not" | "fabric:not" => {
                c.get("value").map(|v| !self.eval(v)).unwrap_or(true)
            }
            "neoforge:and" | "forge:and" | "fabric:and" => self.all(c.get("values")),
            "neoforge:or" | "forge:or" | "fabric:or" => c
                .get("values")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().any(|x| self.eval(x)))
                .unwrap_or(false),
            "neoforge:true" | "forge:true" => true,
            "neoforge:false" | "forge:false" => false,
            other => {
                // mod-specific config conditions, e.g. tectonic:config {key}
                if let Some(key) = c.get("key").and_then(|k| k.as_str()) {
                    if let Some(v) = self.flags.get(&format!("{other}/{key}")) {
                        return *v;
                    }
                    return false;
                }
                // unknown conditions (item_exists, tag_empty, ...) default to true
                true
            }
        }
    }
    pub fn all(&self, v: Option<&Value>) -> bool {
        match v {
            None => true,
            Some(Value::Array(a)) => a.iter().all(|x| self.eval(x)),
            Some(o @ Value::Object(_)) => self.eval(o),
            _ => true,
        }
    }
}

impl Registry {
    pub fn get(&self, registry: &str, id: &str) -> Option<&Value> {
        self.files.get(&(registry.to_string(), id.to_string()))
    }

    pub fn ids(&self, registry: &str) -> Vec<String> {
        let mut v: Vec<String> = self
            .files
            .keys()
            .filter(|(r, _)| r == registry)
            .map(|(_, i)| i.clone())
            .collect();
        v.sort();
        v
    }

    /// Builds the registry from layered sources (lowest priority first).
    pub fn build(sources: &[Source], loader: Loader, mut env: CondEnv) -> Self {
        let mut reg = Registry {
            loader: Some(loader),
            ..Default::default()
        };
        for s in sources {
            for id in s.mod_ids() {
                env.mods.insert(id);
            }
        }
        env.mods.insert("minecraft".into());
        reg.mods = env.mods.clone();

        // Order: every source's root pack in source order, then nested built-in packs (they are
        // registered by mods at the top of the stack), so they override plain mod data.
        let mut roots: Vec<(usize, String)> = vec![];
        let mut nested: Vec<(usize, String)> = vec![];
        for (i, s) in sources.iter().enumerate() {
            for r in s.pack_roots() {
                if r.is_empty() {
                    roots.push((i, r));
                } else {
                    nested.push((i, r));
                }
            }
        }
        roots.extend(nested);
        for (i, root) in roots {
            let s = &sources[i];
            reg.sources.push(format!(
                "{}{}",
                s.name,
                if root.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", root.trim_end_matches('/'))
                }
            ));
            let mut dirs = vec![root.clone()];
            if let Some(meta) = s
                .files
                .get(&format!("{root}pack.mcmeta"))
                .and_then(|b| serde_json::from_slice::<Value>(b).ok())
            {
                let key = match loader {
                    Loader::NeoForge => "neoforge:overlays",
                    Loader::Fabric => "fabric:overlays",
                    Loader::Vanilla => "overlays",
                };
                for k in ["overlays", key] {
                    if let Some(entries) = meta
                        .get(k)
                        .and_then(|o| o.get("entries"))
                        .and_then(|e| e.as_array())
                    {
                        for e in entries {
                            let dir = e.get("directory").and_then(|d| d.as_str()).unwrap_or("");
                            let fmt_ok = e
                                .get("formats")
                                .map(|f| format_matches(f, PACK_FORMAT_1_21_1))
                                .unwrap_or(true);
                            let cond_ok = env.all(e.get("neoforge:conditions"))
                                && env.all(e.get("condition"));
                            if !dir.is_empty() && fmt_ok && cond_ok {
                                let d = format!("{root}{dir}/");
                                if !dirs.contains(&d) {
                                    dirs.push(d);
                                }
                            }
                        }
                    }
                }
            }
            for dir in dirs {
                reg.add_dir(s, &dir, loader, &env);
            }
        }
        reg
    }

    fn add_dir(&mut self, s: &Source, dir: &str, loader: Loader, env: &CondEnv) {
        let prefix = format!("{dir}data/");
        for (path, bytes) in s.files.range(prefix.clone()..) {
            let Some(rest) = path.strip_prefix(&prefix) else {
                break;
            };
            if !rest.ends_with(".json") {
                continue;
            }
            let Some((ns, tail)) = rest.split_once('/') else {
                continue;
            };
            let tail = &tail[..tail.len() - 5];
            let (is_tag, tail) = match tail.strip_prefix("tags/") {
                Some(t) => (true, t),
                None => (false, tail),
            };
            let Some((registry, id)) = split_registry(tail) else {
                continue;
            };
            let v: Value = match serde_json::from_slice(bytes)
                .or_else(|_| serde_json::from_str(&lenient(&String::from_utf8_lossy(bytes))))
            {
                Ok(v) => v,
                Err(e) => {
                    self.warnings
                        .push(format!("{}: bad json {path}: {e}", s.name));
                    continue;
                }
            };
            let cond_key = match loader {
                Loader::Fabric => "fabric:load_conditions",
                _ => "neoforge:conditions",
            };
            if !env.all(v.get(cond_key)) {
                continue;
            }
            let key = (registry.to_string(), format!("{ns}:{id}"));
            if is_tag {
                let layers = self.tag_layers.entry(key).or_default();
                if v.get("replace").and_then(|r| r.as_bool()).unwrap_or(false) {
                    layers.clear();
                }
                layers.push(v);
            } else {
                self.files.insert(key, v);
            }
        }
    }

    /// Resolves a tag (without leading '#') into concrete ids.
    pub fn tag(&self, registry: &str, id: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let mut seen = HashSet::new();
        self.tag_into(registry, id, &mut out, &mut seen);
        out
    }

    fn tag_into(
        &self,
        registry: &str,
        id: &str,
        out: &mut HashSet<String>,
        seen: &mut HashSet<String>,
    ) {
        if !seen.insert(id.to_string()) {
            return;
        }
        let Some(layers) = self.tag_layers.get(&(registry.to_string(), id.to_string())) else {
            return;
        };
        let mut removed: Vec<String> = vec![];
        for l in layers {
            for e in l
                .get("values")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
            {
                let s = match e {
                    Value::String(s) => s.clone(),
                    Value::Object(o) => o
                        .get("id")
                        .and_then(|i| i.as_str())
                        .unwrap_or("")
                        .to_string(),
                    _ => continue,
                };
                if let Some(t) = s.strip_prefix('#') {
                    self.tag_into(registry, t, out, seen);
                } else if !s.is_empty() {
                    out.insert(s);
                }
            }
            for e in l
                .get("remove")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
            {
                if let Some(s) = e.as_str() {
                    removed.push(s.to_string());
                }
            }
        }
        for r in removed {
            if let Some(t) = r.strip_prefix('#') {
                for x in self.tag(registry, t) {
                    out.remove(&x);
                }
            } else {
                out.remove(&r);
            }
        }
    }

    /// Resolves a "holder set" value: "#tag", "id", or ["id", ...].
    pub fn holder_set(&self, registry: &str, v: &Value) -> HashSet<String> {
        match v {
            Value::String(s) => match s.strip_prefix('#') {
                Some(t) => self.tag(registry, t),
                None => [s.clone()].into_iter().collect(),
            },
            Value::Array(a) => a
                .iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect(),
            _ => HashSet::new(),
        }
    }
}

/// Splits "worldgen/structure/foo/bar" into ("worldgen/structure", "foo/bar").
fn split_registry(tail: &str) -> Option<(&str, &str)> {
    const MULTI: [&str; 3] = ["worldgen/", "lithostitched/", "neoforge/"];
    for m in MULTI {
        if let Some(rest) = tail.strip_prefix(m) {
            let (r, id) = rest.split_once('/')?;
            return Some((&tail[..m.len() + r.len()], id));
        }
    }
    tail.split_once('/')
}

/// Finds the jars/zip/folder datapacks of a Minecraft instance directory.
pub fn discover(instance_dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for sub in ["mods", "datapacks"] {
        let d = instance_dir.join(sub);
        if let Ok(rd) = std::fs::read_dir(&d) {
            let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
            v.sort();
            out.extend(v.into_iter().filter(|p| {
                p.is_dir()
                    || p.extension()
                        .map(|e| e == "jar" || e == "zip")
                        .unwrap_or(false)
            }));
        }
    }
    out
}

/// Gson accepts trailing commas and comments; serde_json does not.
fn lenient(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if c == '\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == ',' {
            let mut j = i + 1;
            while j < b.len() && b[j].is_whitespace() {
                j += 1;
            }
            if j < b.len() && (b[j] == ']' || b[j] == '}') {
                i += 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}
