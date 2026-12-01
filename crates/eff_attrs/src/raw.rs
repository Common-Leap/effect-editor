//! Every field of an emitter the named table ([`crate::table`]) does not cover, at any version.
//!
//! The named table holds the fields someone has documented, with plain labels. The format has
//! more: values whose meaning nobody has worked out (`EmitterStatic.val_0x364`), and blocks that
//! only exist at other versions than Smash's (a fourth to sixth texture slot and their
//! animations at 41 and later, the version 36 and 41 colour combiners, the depth mode). So that
//! every one of them can still be changed, this module finds them in the emitter's serialized
//! form, as `effect_library` reads and writes it, and gets and sets them there.
//!
//! A raw field's id is `raw:` and its path in that form (`raw:EmitterStatic.Sampler3.WrapU`,
//! `raw:EmitterStatic.TexPatternAnim3.Table[4]`). [`crate::write`] takes these ids like any
//! other, so an edit of one is recorded and written the same way.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use effect_library::EmitterData;
use serde_json::Value;

use crate::AttrValue;

/// The prefix of a raw field's id.
pub const PREFIX: &str = "raw:";

/// What a raw field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKind {
    Int,
    Float,
    Flag,
    /// One of these names, stored as its place in the list.
    Choice(&'static [&'static str]),
}

/// One field the named table does not cover.
#[derive(Debug, Clone)]
pub struct RawField {
    /// `raw:` and the field's path.
    pub id: String,
    /// The block it is in (`EmitterStatic`, `Combiner`, ...), its group in an editor.
    pub block: String,
    /// The path within the block, its label.
    pub label: String,
    pub kind: RawKind,
}

#[derive(Debug, Clone, PartialEq)]
enum Seg {
    Key(String),
    Index(usize),
}

fn parse(path: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    for part in path.split('.') {
        let mut rest = part;
        if let Some(open) = rest.find('[') {
            out.push(Seg::Key(rest[..open].to_string()));
            rest = &rest[open..];
            while let Some(close) = rest.find(']') {
                if let Ok(i) = rest[1..close].parse() {
                    out.push(Seg::Index(i));
                }
                rest = &rest[close + 1..];
            }
        } else {
            out.push(Seg::Key(rest.to_string()));
        }
    }
    out
}

fn get<'a>(v: &'a Value, path: &[Seg]) -> Option<&'a Value> {
    path.iter().try_fold(v, |v, seg| match seg {
        Seg::Key(k) => v.get(k),
        Seg::Index(i) => v.get(*i),
    })
}

fn get_mut<'a>(v: &'a mut Value, path: &[Seg]) -> Option<&'a mut Value> {
    path.iter().try_fold(v, |v, seg| match seg {
        Seg::Key(k) => v.get_mut(k),
        Seg::Index(i) => v.get_mut(*i),
    })
}

/// Every number and flag in `v`, by path.
fn leaves(v: &Value, path: String, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let at = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                leaves(x, at, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                leaves(x, format!("{path}[{i}]"), out);
            }
        }
        Value::Number(_) | Value::Bool(_) => out.push((path, v.clone())),
        Value::String(name) if choices(&path, name).is_some() => out.push((path, v.clone())),
        Value::String(_) | Value::Null => {}
    }
}

/// How a part from vfx 41 is depth tested, by name. Tears of the Kingdom uses these two.
pub const DEPTH_MODES: &[&str] = &["", "ATEST_ONLY"];

/// The named values a string field of the serialized form at `path` takes, when it is one of the
/// format's named enums (the texture wrap modes, the depth mode).
fn choices(path: &str, name: &str) -> Option<&'static [&'static str]> {
    if path.ends_with("DepthMode") {
        return DEPTH_MODES.contains(&name).then_some(DEPTH_MODES);
    }
    crate::WRAP_MODES
        .contains(&name)
        .then_some(crate::WRAP_MODES)
}

fn kind_of(path: &str, v: &Value) -> RawKind {
    match v {
        Value::String(name) => RawKind::Choice(choices(path, name).unwrap_or(&[])),
        Value::Bool(_) => RawKind::Flag,
        Value::Number(n) if n.is_f64() => RawKind::Float,
        _ => RawKind::Int,
    }
}

/// The raw fields of an emitter of vfx `version`: every number and flag of its serialized form
/// that no named setting changes.
pub fn fields(version: u16) -> &'static [RawField] {
    static CACHE: OnceLock<std::sync::Mutex<BTreeMap<u16, &'static [RawField]>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    cache
        .entry(version)
        .or_insert_with(|| Box::leak(find(version).into_boxed_slice()))
}

fn find(version: u16) -> Vec<RawField> {
    let blank = crate::blank_emitter_data(version);
    let Ok(base) = serde_json::to_value(&blank) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    leaves(&base, String::new(), &mut all);
    // A leaf a named setting moves is that setting's; probe each with values unlike the blank's.
    let mut reached = std::collections::BTreeSet::new();
    for attr in crate::table() {
        for probe in [AttrValue::Int(1), AttrValue::Float(0.5), AttrValue::UInt(3)] {
            let mut d = blank.clone();
            (attr.set)(&mut d, probe);
            let Ok(after) = serde_json::to_value(&d) else {
                continue;
            };
            for (path, was) in &all {
                if get(&after, &parse(path)) != Some(was) {
                    reached.insert(path.clone());
                }
            }
        }
    }
    all.into_iter()
        .filter(|(path, _)| !reached.contains(path))
        // The format's padding and reserved words: the game reads nothing from them.
        .filter(|(path, _)| {
            let lower = path.to_ascii_lowercase();
            !lower.contains("padding") && !lower.contains("reserved")
        })
        // Only what the version's bytes hold: the library's struct has fields some versions do
        // not store (Breath of the Wild's files have no `ChildInheritance.UnknownV40`).
        .filter(|(path, value)| stored(&blank, version, path, value))
        .map(|(path, value)| {
            let kind = kind_of(&path, &value);
            let (block, label) = match path.split_once('.') {
                Some((block, rest)) => (block.to_string(), rest.to_string()),
                None => ("Emitter".to_string(), path.clone()),
            };
            RawField {
                id: format!("{PREFIX}{path}"),
                block,
                label,
                kind,
            }
        })
        .collect()
}

/// Whether a field at `path` keeps a changed value through the bytes of vfx `version`.
fn stored(blank: &EmitterData, version: u16, path: &str, value: &Value) -> bool {
    let id = format!("{PREFIX}{path}");
    let probe = match kind_of(path, value) {
        RawKind::Flag => AttrValue::Int(1),
        RawKind::Int => AttrValue::Int(5),
        RawKind::Float => AttrValue::Float(0.625),
        RawKind::Choice(names) if names.len() > 1 => AttrValue::Int(1),
        RawKind::Choice(_) => return false,
    };
    let mut d = blank.clone();
    if !write(&mut d, &id, probe) {
        return false;
    }
    let Ok(bytes) = d.write(version) else {
        return false;
    };
    let Ok(back) = EmitterData::read(&mut std::io::Cursor::new(&bytes), version) else {
        return false;
    };
    let Ok(v) = serde_json::to_value(&back) else {
        return false;
    };
    get(&v, &parse(path))
        .and_then(|v| value_of(&id, v))
        .is_some_and(|v| v.same(probe))
}

/// Whether `id` names a raw field.
pub fn is_raw(id: &str) -> bool {
    id.starts_with(PREFIX)
}

fn value_of(path: &str, v: &Value) -> Option<AttrValue> {
    match v {
        Value::String(name) => choices(path, name)
            .and_then(|names| names.iter().position(|n| n == name))
            .map(|at| AttrValue::Int(at as i64)),
        Value::Bool(b) => Some(AttrValue::Int(*b as i64)),
        Value::Number(n) => n
            .as_i64()
            .map(AttrValue::Int)
            .or_else(|| n.as_u64().map(AttrValue::UInt))
            .or_else(|| n.as_f64().map(|f| AttrValue::Float(f as f32))),
        _ => None,
    }
}

/// Every raw field of `data` (an emitter of vfx `version`) with its value.
pub fn read(data: &EmitterData, version: u16) -> BTreeMap<String, AttrValue> {
    let Ok(v) = serde_json::to_value(data) else {
        return BTreeMap::new();
    };
    fields(version)
        .iter()
        .filter_map(|f| {
            let path = parse(&f.id[PREFIX.len()..]);
            Some((f.id.clone(), value_of(&f.id, get(&v, &path)?)?))
        })
        .collect()
}

/// Set raw field `id` of `data`. False when `data` has no such field, or the value does not fit
/// it (which leaves `data` as it was).
pub fn write(data: &mut EmitterData, id: &str, value: AttrValue) -> bool {
    let Some(path) = id.strip_prefix(PREFIX) else {
        return false;
    };
    let path = parse(path);
    let Ok(mut v) = serde_json::to_value(&*data) else {
        return false;
    };
    let Some(slot) = get_mut(&mut v, &path) else {
        return false;
    };
    let new = match slot {
        Value::Bool(_) => Value::Bool(value.as_bool()),
        Value::Number(n) if n.is_f64() => match serde_json::Number::from_f64(value.as_f32() as f64)
        {
            Some(n) => Value::Number(n),
            None => return false,
        },
        Value::Number(n) if n.is_u64() => Value::from(value.as_u64()),
        Value::Number(_) => Value::from(value.as_i64()),
        Value::String(name) => {
            match choices(id, name).and_then(|n| n.get(value.as_i64().max(0) as usize)) {
                Some(new) => Value::String(new.to_string()),
                None => return false,
            }
        }
        _ => return false,
    };
    *slot = new;
    match reparse(data, v) {
        Some(back) => {
            *data = back;
            true
        }
        None => false,
    }
}

/// `data` read back from its serialized form `v`. The combiner is an untagged enum whose
/// variants share field names, so deserializing settles on the first that fits, and the writer
/// writes nothing for a variant its version does not expect: the emitter's own variant is kept.
fn reparse(data: &EmitterData, v: Value) -> Option<EmitterData> {
    let mut back = serde_json::from_value::<EmitterData>(v.clone()).ok()?;
    if let (Some(own), Some(json)) = (&data.combiner, v.get("Combiner")) {
        use effect_library::emitter::EmitterCombinerVariant as C;
        back.combiner = Some(match own {
            C::Legacy(_) => C::Legacy(serde_json::from_value(json.clone()).ok()?),
            C::V36(_) => C::V36(serde_json::from_value(json.clone()).ok()?),
            C::V40(_) => C::V40(serde_json::from_value(json.clone()).ok()?),
        });
    }
    Some(back)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSIONS: [u16; 7] = [20, 22, 36, 37, 41, 50, 52];

    /// The serialized form round trips: an emitter read back from it writes the same bytes.
    #[test]
    fn the_serialized_form_round_trips_at_every_version() {
        let mut failed = Vec::new();
        for version in VERSIONS {
            let mut d = crate::blank_emitter_data(version);
            for (n, f) in fields(version).iter().enumerate() {
                let value = match f.kind {
                    RawKind::Flag => AttrValue::Int((n % 2) as i64),
                    RawKind::Int => AttrValue::Int((n % 7) as i64),
                    RawKind::Float => AttrValue::Float(n as f32 * 0.25),
                    RawKind::Choice(names) => AttrValue::Int((n % names.len()) as i64),
                };
                if !write(&mut d, &f.id, value) {
                    failed.push(format!("{version} {}", f.id));
                }
            }
            let bytes = d.write(version).unwrap();
            assert_eq!(
                bytes.len(),
                crate::blank_emitter_data(version)
                    .write(version)
                    .unwrap()
                    .len(),
                "version {version}: raw writes changed the emitter's size"
            );
            let back = reparse(&d, serde_json::to_value(&d).unwrap()).unwrap();
            assert!(back.write(version).unwrap() == bytes, "version {version}");
            let read_back = read(&back, version);
            assert_eq!(read_back, read(&d, version));
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// Together, the named table and the raw fields reach every number and flag of an emitter.
    #[test]
    fn every_field_is_reachable_at_every_version() {
        let mut failed = Vec::new();
        for version in VERSIONS {
            let blank = crate::blank_emitter_data(version);
            let named = crate::read_all(&blank)
                .iter()
                .filter(|v| v.is_some())
                .count();
            let raw = fields(version).len();
            let mut all = Vec::new();
            leaves(
                &serde_json::to_value(&blank).unwrap(),
                String::new(),
                &mut all,
            );
            assert!(named + raw >= all.len() / 2, "version {version}");
            // Each raw field writes and reads back on its own.
            for f in fields(version) {
                let mut d = blank.clone();
                let value = match f.kind {
                    RawKind::Flag => AttrValue::Int(1),
                    RawKind::Int => AttrValue::Int(3),
                    RawKind::Float => AttrValue::Float(0.75),
                    RawKind::Choice(names) => AttrValue::Int(names.len() as i64 - 1),
                };
                if !crate::write(&mut d, &f.id, value)
                    || !read(&d, version).get(&f.id).is_some_and(|v| v.same(value))
                {
                    failed.push(format!(
                        "{version} {} {:?}",
                        f.id,
                        read(&d, version).get(&f.id)
                    ));
                }
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
        // The later versions' extra blocks are among them.
        assert!(fields(41).iter().any(|f| f.id.contains("Sampler3")));
        assert!(fields(41).iter().any(|f| f.id.contains("TexPatternAnim3")));
        assert!(fields(41)
            .iter()
            .any(|f| f.id == "raw:Sampler3.WrapU" && matches!(f.kind, RawKind::Choice(_))));
        assert!(!fields(22).iter().any(|f| f.id.contains("Sampler3")));
    }

    #[test]
    fn a_field_an_emitter_lacks_is_not_written() {
        let mut d = crate::blank_emitter_data(22);
        assert!(!write(
            &mut d,
            "raw:EmitterStatic.Sampler3.WrapU",
            AttrValue::Int(1)
        ));
        assert!(!write(&mut d, "raw:No.Such", AttrValue::Int(1)));
        assert!(!write(&mut d, "emission.rate", AttrValue::Int(1)));
    }

    /// The game's own parts: reading each through the serialized form and back changes no byte.
    #[test]
    fn every_game_part_round_trips_through_the_serialized_form() {
        let Some(root) = std::env::var_os("EFF_CORPUS_ROOT")
            .or_else(|| std::env::var_os("VISIONARY_EFF_ROOT"))
            .map(std::path::PathBuf::from)
        else {
            eprintln!("skipped: set EFF_CORPUS_ROOT to the folder holding effect/");
            return;
        };
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out)
                } else if p.extension().is_some_and(|x| x == "eff") {
                    out.push(p)
                }
            }
        }
        fn each<'a>(e: &'a [effect_library::structs::Emitter], out: &mut Vec<&'a EmitterData>) {
            for x in e {
                out.push(&x.data);
                each(&x.children, out);
            }
        }
        let mut files = Vec::new();
        walk(&root.join("effect"), &mut files);
        let mut parts = 0;
        for path in &files {
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            let Ok(file) = effect_library::NamcoEffectFile::load(&bytes) else {
                continue;
            };
            let Some(ptcl) = file.ptcl_file.as_ref() else {
                continue;
            };
            let mut all = Vec::new();
            for set in &ptcl.emitter_list.emitter_sets {
                each(&set.emitters, &mut all);
            }
            for d in all {
                let back = reparse(d, serde_json::to_value(d).unwrap()).unwrap();
                assert!(
                    back.write(ptcl.vfx_version).unwrap() == d.write(ptcl.vfx_version).unwrap(),
                    "{} {}",
                    path.display(),
                    d.display_name()
                );
                parts += 1;
            }
        }
        assert!(parts > 30_000, "{parts}");
    }
}
