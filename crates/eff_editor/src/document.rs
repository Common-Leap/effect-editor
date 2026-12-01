//! An open effect file: the file as it was opened, the edits made to it, and the file those
//! edits make.
//!
//! The edits are `eff_edit`'s declarative [`EffMod`], the same record Visionary keeps in its
//! projects, so a file written here is byte for byte what Visionary would write for the same
//! edits, and everything the edits leave alone stays as it was. Undo and redo step between
//! whole edit records; they are small, so each step keeps a copy.
//!
//! Building the edited file takes a few milliseconds for a small file and a few hundred for a
//! fighter's, so [`Document::request_build`] runs it on a worker thread and [`Document::poll`]
//! picks the result up; until then the last good build stays on show.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use eff_attrs::AttrValue;
use eff_edit::container::{self, Container};
use eff_edit::edits::{
    AuthoredEdit, EffMod, EmitterFieldEdits, EmitterRoster, EmitterSlot, NewEffect, NewPart,
    TextureAddition, TextureImport,
};
use eff_edit::model::{EmitterDef, LoadedEffect};

/// A part of the built file: its set and its place in the set, parents first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartRef {
    pub set: usize,
    pub part: usize,
}

/// One of the colour, opacity and size tables a part animates over its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyTable {
    Color0,
    Alpha0,
    Color1,
    Alpha1,
    Scale,
    Param,
}

impl KeyTable {
    pub const ALL: [KeyTable; 6] = [
        KeyTable::Color0,
        KeyTable::Alpha0,
        KeyTable::Color1,
        KeyTable::Alpha1,
        KeyTable::Scale,
        KeyTable::Param,
    ];

    /// The table's name in the attribute ids (`emitter_static.<name>.keys[n].x`).
    pub fn id(self) -> &'static str {
        match self {
            KeyTable::Color0 => "color0",
            KeyTable::Alpha0 => "alpha0",
            KeyTable::Color1 => "color1",
            KeyTable::Alpha1 => "alpha1",
            KeyTable::Scale => "scale_anim",
            KeyTable::Param => "param_anim",
        }
    }

    /// The id of the setting that says how many keys run.
    pub fn count_id(self) -> &'static str {
        match self {
            KeyTable::Color0 => "emitter_static.num_color0_keys",
            KeyTable::Alpha0 => "emitter_static.num_alpha0_keys",
            KeyTable::Color1 => "emitter_static.num_color1_keys",
            KeyTable::Alpha1 => "emitter_static.num_alpha1_keys",
            KeyTable::Scale => "emitter_static.num_scale_keys",
            KeyTable::Param => "emitter_static.num_param_keys",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            KeyTable::Color0 => "Colour over life",
            KeyTable::Alpha0 => "Opacity over life",
            KeyTable::Color1 => "Second colour over life",
            KeyTable::Alpha1 => "Second opacity over life",
            KeyTable::Scale => "Size over life",
            KeyTable::Param => "Shader values over life",
        }
    }

    /// How many of x, y, z the table uses: colours all three, opacities one, sizes two.
    pub fn channels(self) -> usize {
        match self {
            KeyTable::Color0 | KeyTable::Color1 | KeyTable::Param => 3,
            KeyTable::Alpha0 | KeyTable::Alpha1 => 1,
            KeyTable::Scale => 2,
        }
    }
}

/// One key of a [`KeyTable`]: when in the particle's life (0 to 1) and its x, y and z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    pub time: f32,
    pub value: [f32; 3],
}

/// The edited file, read back.
pub struct Built {
    /// The file, wrapped as an `.eff` (see [`eff_edit::container`]).
    pub bytes: Arc<Vec<u8>>,
    pub view: Arc<LoadedEffect>,
    /// What the build changed on the way without being asked, or could not do: a part that keeps
    /// its own shader, a texture that was not found.
    pub warnings: Vec<String>,
    /// The structural checks the game's loader relies on that the file fails. Empty for any
    /// file this program writes; it refuses to write one that is not.
    pub problems: Vec<String>,
    pub took: Duration,
}

/// Where the parts another file lends come from: the folder holding the game's `effect` folder.
pub type DonorRoot = Option<PathBuf>;

fn build(source: &[u8], edits: &EffMod, donors: &DonorRoot) -> Result<Built> {
    let started = Instant::now();
    let resolve = |rel: &str| {
        donors
            .as_ref()
            .map(|root| root.join(rel))
            .filter(|p| p.is_file())
    };
    let (bytes, warnings) = if edits.is_empty() {
        (source.to_vec(), Vec::new())
    } else {
        eff_edit::export::rebuild_eff_bytes_reporting(source, edits, &resolve)?
    };
    let view = eff_edit::model::load_effect_bytes(&bytes).context("reading the built file")?;
    let problems = eff_edit::validate::problems(&bytes);
    Ok(Built {
        bytes: Arc::new(bytes),
        view: Arc::new(view),
        warnings,
        problems,
        took: started.elapsed(),
    })
}

/// The state of the latest build.
#[derive(Debug, Clone, PartialEq)]
pub enum BuildState {
    /// The shown file is the edits' file.
    Ready,
    /// A build for newer edits is running.
    Building,
    /// The newest edits could not be built; the shown file is an older one.
    Failed(String),
}

pub struct Document {
    /// Where the file was opened from and saves to; `None` for a new file until saved.
    pub path: Option<PathBuf>,
    pub container: Container,
    /// The file as opened, in `.eff` form.
    source: Arc<Vec<u8>>,
    source_view: Arc<LoadedEffect>,
    edits: EffMod,
    saved: EffMod,
    undo: Vec<EffMod>,
    redo: Vec<EffMod>,
    built: Built,
    state: BuildState,
    /// Numbers builds: the edits' newest, and the one on show.
    generation: u64,
    shown: u64,
    pending: Option<mpsc::Receiver<(u64, Result<Built>)>>,
    /// Edits made while a build ran: one more build starts when it ends.
    queued: bool,
    /// The gesture the last edit belongs to (a drag of one setting): further edits of it change
    /// that undo step instead of adding one.
    gesture: Option<String>,
    pub donors: DonorRoot,
}

/// Most undo steps kept.
const UNDO_LIMIT: usize = 200;

impl Document {
    /// A file read from `bytes`; `path` is where it saves.
    pub fn from_bytes(bytes: Vec<u8>, path: Option<PathBuf>) -> Result<Self> {
        let container = container::detect(&bytes).ok_or_else(|| {
            anyhow!("this is not an effect file (it starts with neither EFFN nor VFXB)")
        })?;
        let source = match container {
            Container::Eff => bytes,
            Container::Ptcl => container::wrap_ptcl(&bytes),
        };
        let source = Arc::new(source);
        let built = build(&source, &EffMod::default(), &None)?;
        let source_rel = path
            .as_deref()
            .map(|p| eff_edit::edits::eff_game_rel(p, None))
            .unwrap_or_default();
        Ok(Self {
            path,
            container,
            source_view: built.view.clone(),
            source,
            edits: EffMod {
                source_rel: source_rel.clone(),
                ..Default::default()
            },
            saved: EffMod {
                source_rel,
                ..Default::default()
            },
            undo: Vec::new(),
            redo: Vec::new(),
            built,
            state: BuildState::Ready,
            generation: 0,
            shown: 0,
            pending: None,
            queued: false,
            gesture: None,
            donors: None,
        })
    }

    /// Open the file at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        Self::from_bytes(bytes, Some(path.to_path_buf()))
            .with_context(|| format!("opening {}", path.display()))
    }

    /// A new, empty file.
    pub fn new_file(container: Container) -> Self {
        Self::from_bytes(container::blank(container), None).expect("an empty file always reads")
    }

    pub fn edits(&self) -> &EffMod {
        &self.edits
    }

    /// The edited file as last built.
    pub fn built(&self) -> &Built {
        &self.built
    }

    pub fn view(&self) -> &LoadedEffect {
        &self.built.view
    }

    /// The file as opened.
    pub fn source_view(&self) -> &LoadedEffect {
        &self.source_view
    }

    pub fn state(&self) -> &BuildState {
        &self.state
    }

    /// Whether there are edits not saved yet.
    pub fn is_dirty(&self) -> bool {
        self.edits != self.saved || self.path.is_none()
    }

    /// Whether edits were made since the file was opened or last saved.
    pub fn has_unsaved_edits(&self) -> bool {
        self.edits != self.saved
    }

    /// Treat the current edits as dealt with: the user chose not to save them.
    pub fn forget_unsaved(&mut self) {
        self.saved = self.edits.clone();
    }

    /// The file's name for a title or a tab.
    pub fn title(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("Untitled.{}", self.container.extension()))
    }

    /// The vfx version of the file.
    pub fn vfx_version(&self) -> u16 {
        container::vfx_version(&self.source).unwrap_or(0)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        self.gesture = None;
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.edits, previous));
            self.request_build();
        }
    }

    pub fn redo(&mut self) {
        self.gesture = None;
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.edits, next));
            self.request_build();
        }
    }

    /// Change the edits with `f`, as one undo step. Nothing is recorded when `f` changes nothing
    /// or fails, and the edits are left as they were on failure.
    pub fn edit(&mut self, f: impl FnOnce(&mut EffMod, &LoadedEffect) -> Result<()>) -> Result<()> {
        self.edit_in(None, f)
    }

    /// [`Self::edit`] as part of `gesture`: while the same gesture goes on (a drag), its edits
    /// make one undo step. [`Self::end_gesture`] ends it.
    pub fn edit_in(
        &mut self,
        gesture: Option<&str>,
        f: impl FnOnce(&mut EffMod, &LoadedEffect) -> Result<()>,
    ) -> Result<()> {
        let before = self.edits.clone();
        let view = self.built.view.clone();
        if let Err(e) = f(&mut self.edits, &view) {
            self.edits = before;
            return Err(e);
        }
        if self.edits == before {
            return Ok(());
        }
        let same_gesture = gesture.is_some() && self.gesture.as_deref() == gesture;
        if !same_gesture {
            self.undo.push(before);
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.gesture = gesture.map(str::to_string);
        self.redo.clear();
        self.request_build();
        Ok(())
    }

    /// The gesture under way is over: the next edit is a new undo step.
    pub fn end_gesture(&mut self) {
        self.gesture = None;
    }

    /// Start building the current edits, or have them built once the running build ends.
    pub fn request_build(&mut self) {
        self.generation += 1;
        if self.pending.is_some() {
            self.queued = true;
            return;
        }
        self.spawn_build();
    }

    fn spawn_build(&mut self) {
        let generation = self.generation;
        let (send, receive) = mpsc::channel();
        let (source, edits, donors) =
            (self.source.clone(), self.edits.clone(), self.donors.clone());
        let spawned = std::thread::Builder::new()
            .name("effect build".into())
            .spawn(move || {
                let _ = send.send((generation, build(&source, &edits, &donors)));
            });
        match spawned {
            Ok(_) => {
                self.pending = Some(receive);
                self.state = BuildState::Building;
            }
            Err(e) => self.state = BuildState::Failed(e.to_string()),
        }
    }

    /// Take a finished build. Returns whether the shown file changed.
    pub fn poll(&mut self) -> bool {
        let Some(receive) = &self.pending else {
            return false;
        };
        let (generation, result) = match receive.try_recv() {
            Ok(done) => done,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                self.state = BuildState::Failed("the build stopped".into());
                return false;
            }
        };
        self.pending = None;
        let changed = match result {
            Ok(built) if generation > self.shown => {
                self.built = built;
                self.shown = generation;
                self.state = BuildState::Ready;
                true
            }
            Ok(_) => false,
            Err(e) => {
                self.state = BuildState::Failed(format!("{e:#}"));
                false
            }
        };
        if self.queued {
            self.queued = false;
            self.spawn_build();
        }
        changed
    }

    /// Wait for the running build, for tests and for saving.
    pub fn finish_build(&mut self) -> &BuildState {
        while self.pending.is_some() {
            if !self.poll() && self.pending.is_some() {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        &self.state
    }

    /// The bytes a save writes: the edited file in the file's own form.
    pub fn file_bytes(&mut self) -> Result<Vec<u8>> {
        if let BuildState::Failed(why) = self.finish_build().clone() {
            bail!("the edits could not be built: {why}");
        }
        if let Some(problem) = self.built.problems.first() {
            bail!("the edited file would not load in game: {problem}");
        }
        match self.container {
            Container::Eff => Ok(self.built.bytes.to_vec()),
            Container::Ptcl => container::unwrap_ptcl(&self.built.bytes),
        }
    }

    /// Write the edited file to its path, or to `path`, which it then saves to.
    pub fn save(&mut self, path: Option<&Path>) -> Result<PathBuf> {
        let path = match path.or(self.path.as_deref()) {
            Some(path) => path.to_path_buf(),
            None => bail!("the file has no place to save to yet"),
        };
        let bytes = self.file_bytes()?;
        let mut partial = path.as_os_str().to_owned();
        partial.push(".partial");
        let partial = PathBuf::from(partial);
        std::fs::write(&partial, &bytes).with_context(|| format!("writing {}", path.display()))?;
        std::fs::rename(&partial, &path).with_context(|| format!("writing {}", path.display()))?;
        self.path = Some(path.clone());
        self.saved = self.edits.clone();
        Ok(path)
    }

    // ---- Reading the built file ----

    /// The part at `at` in the built file.
    pub fn part(&self, at: PartRef) -> Option<&EmitterDef> {
        self.view()
            .ptcl
            .emitter_sets
            .get(at.set)?
            .emitters
            .get(at.part)
    }

    /// A setting of a part: the value it is edited to, or the built file's. Reading the edit
    /// first shows a change the moment it is made, before the file is built again.
    pub fn attr(&self, at: PartRef, id: &str) -> Option<AttrValue> {
        let part = self.part(at)?;
        let built = match eff_attrs::index_of(id) {
            Some(index) => part.attrs.get(index).copied().flatten()?,
            None => *part.raw.get(id)?,
        };
        let edited = self
            .authored_for(at)
            .and_then(|edit| edit.fields.attrs.get(id).copied());
        Some(edited.unwrap_or(built))
    }

    /// The keys of one of a part's tables that run, as the built file has them.
    pub fn keys(&self, at: PartRef, table: KeyTable) -> Vec<Key> {
        let count = self
            .attr(at, table.count_id())
            .map(|v| v.as_i64().clamp(0, eff_attrs::KEY_SLOTS as i64) as usize)
            .unwrap_or(0);
        (0..count.max(1))
            .map(|n| {
                let get = |field: &str| {
                    self.attr(
                        at,
                        &format!("emitter_static.{}.keys[{n}].{field}", table.id()),
                    )
                    .map(AttrValue::as_f32)
                    .unwrap_or(0.0)
                };
                Key {
                    time: get("time"),
                    value: [get("x"), get("y"), get("z")],
                }
            })
            .collect()
    }

    /// Whether a part's setting differs from the file as opened (or, for a part made here, from
    /// what it was made as).
    pub fn is_edited(&self, at: PartRef, id: &str) -> bool {
        self.authored_for(at)
            .is_some_and(|edit| edit.fields.attrs.contains_key(id))
    }

    /// How many settings of a part are edited.
    pub fn edited_count(&self, at: PartRef) -> usize {
        self.authored_for(at).map_or(0, |edit| edit.fields.count())
    }

    fn names(&self, at: PartRef) -> Option<(String, String, String)> {
        let view = self.view();
        let set = view.ptcl.emitter_sets.get(at.set)?;
        let part = set.emitters.get(at.part)?;
        let entry = view
            .entries
            .iter()
            .find(|e| e.set_idx == Some(at.set))
            .map(|e| e.name.clone())
            .unwrap_or_default();
        Some((set.name.clone(), entry, part.name.clone()))
    }

    fn authored_for(&self, at: PartRef) -> Option<&AuthoredEdit> {
        let (set, _, part) = self.names(at)?;
        self.edits
            .authored
            .iter()
            .find(|e| e.set_name == set && e.emitter_name == part)
    }

    // ---- Settings ----

    /// Set one of a part's settings.
    pub fn set_attr(&mut self, at: PartRef, id: &str, value: AttrValue) -> Result<()> {
        self.set_attrs(at, &[(id.to_string(), value)])
    }

    /// Set several of a part's settings as one undo step.
    pub fn set_attrs(&mut self, at: PartRef, values: &[(String, AttrValue)]) -> Result<()> {
        self.set_attrs_in(None, at, values)
    }

    /// [`Self::set_attrs`] as part of a gesture (see [`Self::edit_in`]).
    pub fn set_attrs_in(
        &mut self,
        gesture: Option<&str>,
        at: PartRef,
        values: &[(String, AttrValue)],
    ) -> Result<()> {
        for (id, value) in values {
            let known = eff_attrs::index_of(id).is_some()
                || self.part(at).is_some_and(|p| p.raw.contains_key(id));
            if !known {
                bail!("'{id}' is not a setting");
            }
            if !value.is_storable() {
                bail!("'{id}' cannot be {value:?}");
            }
        }
        let (set, entry, part) = self.names(at).ok_or_else(|| anyhow!("no such part"))?;
        self.edit_in(gesture, |edits, _| {
            let edit = authored_mut(edits, &set, &entry, at, &part);
            for (id, value) in values {
                edit.fields.attrs.insert(id.clone(), *value);
            }
            Ok(())
        })
    }

    /// Put a part's setting back to the file's own value.
    pub fn reset_attr(&mut self, at: PartRef, id: &str) -> Result<()> {
        let (set, _, part) = self.names(at).ok_or_else(|| anyhow!("no such part"))?;
        self.edit(|edits, _| {
            if let Some(edit) = edits
                .authored
                .iter_mut()
                .find(|e| e.set_name == set && e.emitter_name == part)
            {
                edit.fields.attrs.remove(id);
            }
            edits.authored.retain(|e| !e.fields.is_empty());
            Ok(())
        })
    }

    /// Put every setting of a part back.
    pub fn reset_part(&mut self, at: PartRef) -> Result<()> {
        let (set, _, part) = self.names(at).ok_or_else(|| anyhow!("no such part"))?;
        self.edit(|edits, _| {
            edits
                .authored
                .retain(|e| !(e.set_name == set && e.emitter_name == part));
            Ok(())
        })
    }

    /// Replace one of a part's key tables. 1 to 8 keys, in time order.
    pub fn set_keys(&mut self, at: PartRef, table: KeyTable, keys: &[Key]) -> Result<()> {
        self.set_keys_in(None, at, table, keys)
    }

    /// [`Self::set_keys`] as part of a gesture (see [`Self::edit_in`]).
    pub fn set_keys_in(
        &mut self,
        gesture: Option<&str>,
        at: PartRef,
        table: KeyTable,
        keys: &[Key],
    ) -> Result<()> {
        if keys.is_empty() || keys.len() > eff_attrs::KEY_SLOTS as usize {
            bail!("a table holds 1 to {} keys", eff_attrs::KEY_SLOTS);
        }
        let mut values = Vec::new();
        for (n, key) in keys.iter().enumerate() {
            let field = |f: &str| format!("emitter_static.{}.keys[{n}].{f}", table.id());
            values.push((field("time"), AttrValue::Float(key.time.clamp(0.0, 1.0))));
            for (c, name) in ["x", "y", "z"].iter().enumerate() {
                values.push((field(name), AttrValue::Float(key.value[c])));
            }
        }
        values.push((
            table.count_id().to_string(),
            AttrValue::Int(keys.len() as i64),
        ));
        self.set_attrs_in(gesture, at, &values)
    }

    /// Have the part's shader built anew from its settings when the file is written.
    pub fn rebuild_shader(&mut self, at: PartRef) -> Result<()> {
        self.set_attr(at, "shader_references.shader_index", AttrValue::Int(-1))
    }

    /// The part of the file as opened that `at` is (by its set and its source name), if it is
    /// one of the file's own parts.
    pub fn source_part(&self, at: PartRef) -> Option<&EmitterDef> {
        let (set_name, _, part_name) = self.names(at)?;
        let source_name = self
            .edits
            .rosters
            .iter()
            .find(|r| r.set_name == set_name)
            .and_then(|r| r.slots.get(at.part))
            .map(|slot| {
                if slot.new_part.is_some() || slot.is_foreign() {
                    None
                } else if slot.source_name.is_empty() {
                    Some(part_name.clone())
                } else {
                    Some(slot.source_name.clone())
                }
            })
            .unwrap_or(Some(part_name))?;
        self.source_view
            .ptcl
            .emitter_sets
            .iter()
            .find(|s| s.name == set_name)?
            .emitters
            .iter()
            .find(|p| p.name == source_name)
    }

    /// Replace the data of a part's section `index` (its place among the part's sections) with
    /// `data`, the same length. Recorded as the bytes that differ from the file's own.
    pub fn set_section_data(
        &mut self,
        gesture: Option<&str>,
        at: PartRef,
        index: usize,
        data: &[u8],
    ) -> Result<()> {
        let source = self
            .source_part(at)
            .ok_or_else(|| anyhow!("only the file's own parts have sections to change"))?;
        let was = source
            .subsections
            .get(index)
            .ok_or_else(|| anyhow!("the part has no section {index}"))?;
        if was.data.len() != data.len() {
            bail!("a section keeps its length");
        }
        let magic = was.magic.clone();
        let bytes: std::collections::BTreeMap<usize, u8> = data
            .iter()
            .zip(&was.data)
            .enumerate()
            .filter_map(|(offset, (now, was))| (now != was).then_some((offset, *now)))
            .collect();
        let (set, entry, part) = self.names(at).ok_or_else(|| anyhow!("no such part"))?;
        self.edit_in(gesture, |edits, _| {
            let edit = authored_mut(edits, &set, &entry, at, &part);
            edit.fields.subsections.retain(|s| s.index != index);
            if !bytes.is_empty() {
                edit.fields
                    .subsections
                    .push(eff_edit::edits::SubsectionEdit {
                        index,
                        magic,
                        bytes,
                    });
                edit.fields.subsections.sort_by_key(|s| s.index);
            }
            edits.authored.retain(|e| !e.fields.is_empty());
            Ok(())
        })
    }

    // ---- Effects and parts ----

    /// Every entry and set name the file has, lower case.
    fn taken_names(&self) -> Vec<String> {
        let view = self.view();
        view.entries
            .iter()
            .map(|e| e.name.to_lowercase())
            .chain(view.ptcl.emitter_sets.iter().map(|s| s.name.to_lowercase()))
            .collect()
    }

    /// A name for a new effect not taken in the file: `base`, or `base_2`, `base_3`, ...
    pub fn unique_effect_name(&self, base: &str) -> String {
        let taken = self.taken_names();
        unique(base, |n| taken.contains(&n.to_lowercase()))
    }

    /// Make a new effect named `name` with one part of `preset`. In a file with entries the set
    /// is named `P_<name>` and the entry `name`, as the game's are.
    pub fn add_effect(&mut self, name: &str, preset: NewPart) -> Result<usize> {
        let name = name.trim();
        if name.is_empty() {
            bail!("a new effect needs a name");
        }
        if name.len() > 63 || !name.is_ascii() {
            bail!("effect names are plain letters, digits and underscores, up to 63 of them");
        }
        let has_entries = self.container == Container::Eff;
        let set_name = if has_entries {
            format!("P_{name}")
        } else {
            name.to_string()
        };
        let taken = self.taken_names();
        if taken.contains(&name.to_lowercase()) || taken.contains(&set_name.to_lowercase()) {
            bail!("the file already has an effect called '{name}'");
        }
        let entry_name = if has_entries {
            name.to_string()
        } else {
            String::new()
        };
        let part = eff_edit::create::preset_name(preset).to_lowercase();
        let sets = self.view().ptcl.emitter_sets.len();
        self.edit(|edits, view| {
            Self::dress_new_part(
                edits,
                view,
                &set_name,
                &entry_name,
                &part,
                PartRef { set: sets, part: 0 },
                preset,
            );
            edits.created.push(NewEffect {
                entry_name: entry_name.clone(),
                set_name: set_name.clone(),
            });
            edits.rosters.push(EmitterRoster {
                set_name: set_name.clone(),
                entry_name: entry_name.clone(),
                set_idx: usize::MAX,
                slots: vec![EmitterSlot {
                    name: part,
                    new_part: Some(preset),
                    ..Default::default()
                }],
            });
            Ok(())
        })?;
        self.finish_build();
        self.view()
            .ptcl
            .emitter_sets
            .iter()
            .position(|s| s.name == set_name)
            .ok_or_else(|| anyhow!("the new effect did not build"))
    }

    /// Give a new part of `preset` the picture its preset draws with: the pattern texture (added
    /// to the file once) in its first slot, sampled by its colour and opacity.
    fn dress_new_part(
        edits: &mut EffMod,
        view: &LoadedEffect,
        set_name: &str,
        entry_name: &str,
        part_name: &str,
        at: PartRef,
        preset: NewPart,
    ) {
        let pattern = eff_edit::create::preset_pattern(preset);
        let texture = pattern.texture_name().to_string();
        let in_file = view
            .ptcl
            .bntx_textures
            .iter()
            .any(|t| t.tex_name == texture);
        let queued = edits.textures_new.iter().any(|t| t.texture_name == texture);
        if !in_file && !queued {
            edits.textures_new.push(eff_edit::edits::NewTexture {
                texture_name: texture.clone(),
                png_path: String::new(),
                format: eff_textures::NewFormat::Colour,
                pattern: Some(pattern),
            });
        }
        let edit = authored_mut(edits, set_name, entry_name, at, part_name);
        edit.fields.texture_name = Some(texture);
        for (id, value) in eff_edit::create::textured_settings() {
            edit.fields.attrs.insert(id.to_string(), value);
        }
    }

    /// The roster of `set` in the edits, made from the set as opened if it has none yet.
    fn roster_mut<'a>(
        edits: &'a mut EffMod,
        source: &LoadedEffect,
        view: &LoadedEffect,
        set: usize,
    ) -> Result<&'a mut EmitterRoster> {
        let built = view
            .ptcl
            .emitter_sets
            .get(set)
            .ok_or_else(|| anyhow!("no such effect"))?;
        if let Some(i) = edits.rosters.iter().position(|r| r.set_name == built.name) {
            return Ok(&mut edits.rosters[i]);
        }
        let opened = source
            .ptcl
            .emitter_sets
            .iter()
            .position(|s| s.name == built.name)
            .ok_or_else(|| anyhow!("'{}' is not in the file as opened", built.name))?;
        let entry = view
            .entries
            .iter()
            .find(|e| e.set_idx == Some(set))
            .map(|e| e.name.clone())
            .unwrap_or_default();
        let slots = source.ptcl.emitter_sets[opened]
            .emitters
            .iter()
            .enumerate()
            .map(|(i, part)| EmitterSlot {
                source_idx: i,
                source_name: part.name.clone(),
                depth: part.depth,
                ..Default::default()
            })
            .collect();
        edits.rosters.push(EmitterRoster {
            set_name: built.name.clone(),
            entry_name: entry,
            set_idx: opened,
            slots,
        });
        Ok(edits.rosters.last_mut().expect("just pushed"))
    }

    /// The names of a set's parts in the built file.
    fn part_names(&self, set: usize) -> Vec<String> {
        self.view()
            .ptcl
            .emitter_sets
            .get(set)
            .map(|s| s.emitters.iter().map(|p| p.name.clone()).collect())
            .unwrap_or_default()
    }

    /// Where the subtree of part `at` ends: the first slot after it that is not deeper.
    fn subtree_end(slots: &[EmitterSlot], at: usize) -> usize {
        let depth = slots[at].depth;
        (at + 1..slots.len())
            .find(|&i| slots[i].depth <= depth)
            .unwrap_or(slots.len())
    }

    /// Add a part of `preset` to `set`: at the end, or as the last child of `parent`. Returns
    /// where it lands.
    pub fn add_part(
        &mut self,
        set: usize,
        preset: NewPart,
        parent: Option<usize>,
    ) -> Result<PartRef> {
        let names = self.part_names(set);
        let name = unique(&eff_edit::create::preset_name(preset).to_lowercase(), |n| {
            names.iter().any(|m| m == n)
        });
        let source = self.source_view.clone();
        let mut at = 0;
        self.edit(|edits, view| {
            let roster = Self::roster_mut(edits, &source, view, set)?;
            let (index, depth) = match parent {
                Some(parent) if parent < roster.slots.len() => (
                    Self::subtree_end(&roster.slots, parent),
                    roster.slots[parent].depth.saturating_add(1),
                ),
                Some(_) => bail!("no such part"),
                None => (roster.slots.len(), 0),
            };
            if depth > 1 {
                bail!("a part's children cannot have children of their own");
            }
            roster.slots.insert(
                index,
                EmitterSlot {
                    name: name.clone(),
                    depth,
                    new_part: Some(preset),
                    ..Default::default()
                },
            );
            at = index;
            let (set_name, entry_name) = (roster.set_name.clone(), roster.entry_name.clone());
            Self::dress_new_part(
                edits,
                view,
                &set_name,
                &entry_name,
                &name,
                PartRef { set, part: index },
                preset,
            );
            Ok(())
        })?;
        Ok(PartRef { set, part: at })
    }

    /// Copy a part, with its children, right after it. Its edits come along.
    pub fn duplicate_part(&mut self, at: PartRef) -> Result<PartRef> {
        let names = self.part_names(at.set);
        let (set_name, entry, part_name) = self.names(at).ok_or_else(|| anyhow!("no such part"))?;
        let copy_name = unique(&format!("{part_name}_copy"), |n| {
            names.iter().any(|m| m == n)
        });
        let source = self.source_view.clone();
        let mut landed = 0;
        self.edit(|edits, view| {
            let roster = Self::roster_mut(edits, &source, view, at.set)?;
            if at.part >= roster.slots.len() {
                bail!("no such part");
            }
            let end = Self::subtree_end(&roster.slots, at.part);
            let mut copies: Vec<EmitterSlot> = roster.slots[at.part..end].to_vec();
            let mut renamed = Vec::new();
            for (k, slot) in copies.iter_mut().enumerate() {
                let was = if slot.name.is_empty() {
                    slot.source_name.clone()
                } else {
                    slot.name.clone()
                };
                let now = if k == 0 {
                    copy_name.clone()
                } else {
                    unique(&format!("{was}_copy"), |n| {
                        names.iter().any(|m| m == n) || n == copy_name
                    })
                };
                renamed.push((was, now.clone()));
                slot.name = now;
            }
            roster.slots.splice(end..end, copies);
            landed = end;
            // The copy starts with the original's edits.
            let copied: Vec<AuthoredEdit> = renamed
                .iter()
                .filter_map(|(was, now)| {
                    let edit = edits
                        .authored
                        .iter()
                        .find(|e| e.set_name == set_name && &e.emitter_name == was)?;
                    let mut edit = edit.clone();
                    edit.emitter_name = now.clone();
                    edit.entry_name = entry.clone();
                    Some(edit)
                })
                .collect();
            edits.authored.extend(copied);
            let _ = &part_name;
            Ok(())
        })?;
        Ok(PartRef {
            set: at.set,
            part: landed,
        })
    }

    /// Remove a part and its children.
    pub fn remove_part(&mut self, at: PartRef) -> Result<()> {
        let (set_name, _, _) = self.names(at).ok_or_else(|| anyhow!("no such part"))?;
        let source = self.source_view.clone();
        let doomed: Vec<String> = {
            let names = self.part_names(at.set);
            let set = &self.view().ptcl.emitter_sets[at.set];
            let depth = set.emitters[at.part].depth;
            let end = (at.part + 1..names.len())
                .find(|&i| set.emitters[i].depth <= depth)
                .unwrap_or(names.len());
            names[at.part..end].to_vec()
        };
        self.edit(|edits, view| {
            let roster = Self::roster_mut(edits, &source, view, at.set)?;
            if roster.slots.len() <= 1 {
                bail!("an effect keeps at least one part; remove the effect instead");
            }
            let end = Self::subtree_end(&roster.slots, at.part);
            if end - at.part >= roster.slots.len() {
                bail!("an effect keeps at least one part; remove the effect instead");
            }
            roster.slots.drain(at.part..end);
            edits
                .authored
                .retain(|e| !(e.set_name == set_name && doomed.contains(&e.emitter_name)));
            Ok(())
        })
    }

    /// Move a part (with its children) before the previous sibling (`up`) or after the next.
    pub fn move_part(&mut self, at: PartRef, up: bool) -> Result<PartRef> {
        let source = self.source_view.clone();
        let mut landed = at.part;
        self.edit(|edits, view| {
            let roster = Self::roster_mut(edits, &source, view, at.set)?;
            let slots = &mut roster.slots;
            if at.part >= slots.len() {
                bail!("no such part");
            }
            let depth = slots[at.part].depth;
            let end = Self::subtree_end(slots, at.part);
            if up {
                let Some(previous) = (0..at.part).rev().find(|&i| slots[i].depth <= depth) else {
                    return Ok(());
                };
                if slots[previous].depth < depth {
                    return Ok(());
                }
                let block: Vec<EmitterSlot> = slots.drain(at.part..end).collect();
                slots.splice(previous..previous, block);
                landed = previous;
            } else {
                if end >= slots.len() || slots[end].depth < depth {
                    return Ok(());
                }
                let next_end = Self::subtree_end(slots, end);
                let block: Vec<EmitterSlot> = slots.drain(at.part..end).collect();
                let insert = next_end - block.len();
                landed = insert;
                slots.splice(insert..insert, block);
            }
            Ok(())
        })?;
        Ok(PartRef {
            set: at.set,
            part: landed,
        })
    }

    /// Rename a part. Its edits follow it.
    pub fn rename_part(&mut self, at: PartRef, name: &str) -> Result<()> {
        let name = name.trim().to_string();
        if name.is_empty() || name.len() > 63 || !name.is_ascii() {
            bail!("part names are plain text, 1 to 63 characters");
        }
        let names = self.part_names(at.set);
        let (set_name, _, was) = self.names(at).ok_or_else(|| anyhow!("no such part"))?;
        if was == name {
            return Ok(());
        }
        if names.contains(&name) {
            bail!("this effect already has a part called '{name}'");
        }
        let source = self.source_view.clone();
        self.edit(|edits, view| {
            let roster = Self::roster_mut(edits, &source, view, at.set)?;
            let slot = roster
                .slots
                .get_mut(at.part)
                .ok_or_else(|| anyhow!("no such part"))?;
            slot.name = name.clone();
            for edit in &mut edits.authored {
                if edit.set_name == set_name && edit.emitter_name == was {
                    edit.emitter_name = name.clone();
                }
            }
            Ok(())
        })
    }

    // ---- Entries ----

    /// Change when part `variant` of multi-part effect `entry` starts, and the bone it hangs
    /// off (empty for the effect's own).
    pub fn set_variant(
        &mut self,
        entry: &str,
        variant: usize,
        start_frame: u16,
        bone: &str,
    ) -> Result<()> {
        let view = self.view();
        let info = view
            .entries
            .iter()
            .find(|e| e.name == entry)
            .ok_or_else(|| anyhow!("no effect called '{entry}'"))?;
        if variant >= info.variants.len() {
            bail!("'{entry}' has no part {}", variant + 1);
        }
        if bone.len() > 63 || !bone.is_ascii() {
            bail!("bone names are plain text, up to 63 characters");
        }
        let mut variants: Vec<eff_edit::edits::VariantEdit> = info
            .variants
            .iter()
            .map(|v| eff_edit::edits::VariantEdit {
                start_frame: v.start_frame,
                set_name: v
                    .set_idx
                    .and_then(|s| view.ptcl.emitter_sets.get(s))
                    .map(|s| s.name.clone())
                    .unwrap_or_default(),
                bone: v.bone.clone(),
            })
            .collect();
        variants[variant].start_frame = start_frame;
        variants[variant].bone = bone.to_string();
        let entry = entry.to_string();
        self.edit(|edits, _| {
            match edits.entry_edits.iter_mut().find(|e| e.entry_name == entry) {
                Some(edit) => edit.variants = Some(variants),
                None => edits.entry_edits.push(eff_edit::edits::EntryEdit {
                    entry_name: entry.clone(),
                    emitter_set: None,
                    variants: Some(variants),
                    model: None,
                }),
            }
            Ok(())
        })
    }

    // ---- Textures ----

    /// Put the picture in `png` in place of texture `name`, in that texture's format and size.
    pub fn replace_texture(&mut self, name: &str, png: &Path) -> Result<()> {
        let png = png.to_string_lossy().into_owned();
        self.edit(|edits, _| {
            edits.textures.retain(|t| t.texture_name != name);
            edits.textures.push(TextureImport {
                texture_name: name.to_string(),
                png_path: png,
                raw: false,
            });
            Ok(())
        })
    }

    /// Add a texture named `name`: a copy of `template` (when `png` is `None`) or the picture
    /// in `png`, encoded like `template`.
    pub fn add_texture(&mut self, name: &str, template: &str, png: Option<&Path>) -> Result<()> {
        let names: Vec<String> = self
            .view()
            .ptcl
            .bntx_textures
            .iter()
            .map(|t| t.tex_name.clone())
            .collect();
        if names.iter().any(|n| n == name) {
            bail!("the file already has a texture called '{name}'");
        }
        if !names.iter().any(|n| n == template) {
            bail!("no texture called '{template}'");
        }
        self.edit(|edits, _| {
            edits.textures_added.push(TextureAddition {
                texture_name: name.to_string(),
                template_name: template.to_string(),
                png_path: png
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                raw: false,
            });
            Ok(())
        })
    }

    /// Add a texture named `name` made from the picture in `png`, stored as `format`. Works in a
    /// file with no textures yet.
    pub fn add_new_texture(
        &mut self,
        name: &str,
        png: &Path,
        format: eff_textures::NewFormat,
    ) -> Result<()> {
        let name = name.trim().to_string();
        if name.is_empty() || name.len() > 63 || !name.is_ascii() {
            bail!("texture names are plain text, 1 to 63 characters");
        }
        if self
            .view()
            .ptcl
            .bntx_textures
            .iter()
            .any(|t| t.tex_name == name)
        {
            bail!("the file already has a texture called '{name}'");
        }
        // Read it now, so a picture that cannot be used is refused here rather than at the build.
        let bytes = std::fs::read(png).with_context(|| format!("reading {}", png.display()))?;
        eff_textures::decode_png_rgba(&bytes, Some(4))
            .with_context(|| format!("{} is not a PNG this can read", png.display()))?;
        let png = png.to_string_lossy().into_owned();
        self.edit(|edits, _| {
            edits.textures_new.push(eff_edit::edits::NewTexture {
                texture_name: name.clone(),
                png_path: png,
                format,
                pattern: None,
            });
            Ok(())
        })
    }

    /// Remove texture `name`. Refused while a part samples it.
    pub fn remove_texture(&mut self, name: &str) -> Result<()> {
        let view = self.view();
        let id = view
            .ptcl
            .bntx_textures
            .iter()
            .find(|t| t.tex_name == name)
            .and_then(|t| t.id);
        if let Some(id) = id {
            let users: Vec<String> = view
                .ptcl
                .emitter_sets
                .iter()
                .flat_map(|set| set.emitters.iter().map(move |p| (set, p)))
                .filter(|(_, p)| {
                    (0..3).any(|slot| {
                        eff_attrs::index_of(&format!("sampler{slot}.texture_id"))
                            .and_then(|i| p.attrs.get(i).copied().flatten())
                            .is_some_and(|v| v.as_u64() == id)
                    })
                })
                .map(|(set, p)| format!("{} / {}", set.name, p.name))
                .collect();
            if let Some(user) = users.first() {
                bail!(
                    "'{name}' is drawn by {user}{}; give {} another texture first",
                    if users.len() > 1 {
                        format!(" and {} more", users.len() - 1)
                    } else {
                        String::new()
                    },
                    if users.len() > 1 { "them" } else { "it" }
                );
            }
        }
        let name = name.to_string();
        self.edit(|edits, _| {
            if let Some(i) = edits
                .textures_added
                .iter()
                .position(|t| t.texture_name == name)
            {
                edits.textures_added.remove(i);
            } else if !edits.textures_removed.contains(&name) {
                edits.textures_removed.push(name.clone());
            }
            edits.textures.retain(|t| t.texture_name != name);
            Ok(())
        })
    }

    /// Have texture slot `slot` (0 to 2) of a part sample texture `name`, or nothing.
    pub fn set_part_texture(&mut self, at: PartRef, slot: usize, name: Option<&str>) -> Result<()> {
        if slot > 2 {
            bail!("a part has three texture slots");
        }
        let id = match name {
            None => u64::MAX,
            Some(name) => self
                .view()
                .ptcl
                .bntx_textures
                .iter()
                .find(|t| t.tex_name == name)
                .and_then(|t| t.id)
                .ok_or_else(|| anyhow!("no texture called '{name}' yet"))?,
        };
        self.set_attr(
            at,
            &format!("sampler{slot}.texture_id"),
            AttrValue::UInt(id),
        )
    }
}

/// The edit record of one part, made if it has none.
fn authored_mut<'a>(
    edits: &'a mut EffMod,
    set: &str,
    entry: &str,
    at: PartRef,
    part: &str,
) -> &'a mut AuthoredEdit {
    if let Some(i) = edits
        .authored
        .iter()
        .position(|e| e.set_name == set && e.emitter_name == part)
    {
        let edit = &mut edits.authored[i];
        edit.emitter_idx = at.part;
        return edit;
    }
    edits.authored.push(AuthoredEdit {
        set_name: set.to_string(),
        entry_name: entry.to_string(),
        set_idx: at.set,
        emitter_name: part.to_string(),
        emitter_idx: at.part,
        fields: EmitterFieldEdits::default(),
    });
    edits.authored.last_mut().expect("just pushed")
}

/// `base`, or `base_2`, `base_3`, ... whichever `taken` says is free first.
pub fn unique(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|n| !taken(n))
        .expect("some suffix is free")
}
