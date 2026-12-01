//! The edits made to an effect file, recorded against the file they were made on.
//!
//! An edit is declarative: absolute new values, emitter lists and entry timings named by what
//! they change, never a log of operations. Applying the same edits twice gives the same file, and
//! the source file stays the reference the edits are read against (see [`crate::export`]).
//!
//! These types are what a project file stores, so their serde names are a file format: renaming
//! a field drops that edit from every project saved before.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EffMod {
    /// Source .eff path relative to the dump export root,
    /// e.g. "effect/fighter/mario/ef_mario.eff".
    pub source_rel: String,
    /// The file on disk the edits were made on, when the game path alone leads to another: an
    /// eff opened from a download or a mod.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path: Option<std::path::PathBuf>,
    #[serde(default)]
    pub authored: Vec<AuthoredEdit>,
    /// Emitter sets copied in from a donor eff. Serialized as `one_slot` before the
    /// transplant/one-slot split; the alias keeps pre-split projects loadable.
    #[serde(default, alias = "one_slot")]
    pub transplants: Vec<TransplantOp>,
    /// Pool textures the user replaced with their own image.
    #[serde(default)]
    pub textures: Vec<TextureImport>,
    /// Pool textures the user ADDED, beyond the ones the eff shipped with.
    #[serde(default)]
    pub textures_added: Vec<TextureAddition>,
    /// Names of pool textures the user removed.
    #[serde(default)]
    pub textures_removed: Vec<String>,
    /// Models the user replaced with one of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<ModelImport>,
    /// Emitter sets whose emitter LIST the user changed — emitters removed, duplicated or
    /// re-ordered. Recorded per set, and only for sets that differ from the source.
    #[serde(default)]
    pub rosters: Vec<EmitterRoster>,
    /// Effect entries whose spawn structure the user changed: which parts play at which frame,
    /// and which external model comes with them.
    #[serde(default)]
    pub entry_edits: Vec<EntryEdit>,
    /// Effects made in the editor, each a new emitter set (and, where the file has an entry
    /// table, the entry that plays it). Their parts are a roster's slots like any other's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub created: Vec<NewEffect>,
    /// Textures made from a picture of the user's in a format of their choosing, rather than
    /// shaped like one of the file's ([`TextureAddition`]): a file made from nothing has none to
    /// copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures_new: Vec<NewTexture>,
}

/// A texture made from a picture, in a format the user picked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewTexture {
    pub texture_name: String,
    /// The PNG, read each time the file is written, like a replaced texture's. Empty for a
    /// drawn pattern.
    #[serde(default)]
    pub png_path: String,
    #[serde(default)]
    pub format: eff_textures::NewFormat,
    /// A picture drawn by `eff_textures` instead of read from `png_path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<eff_textures::Pattern>,
}

/// An effect made in the editor rather than copied from one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewEffect {
    /// The name the game spawns it by. Empty in a file without an entry table (a bare `.ptcl`),
    /// where an effect is its emitter set.
    #[serde(default)]
    pub entry_name: String,
    /// The new emitter set's name.
    pub set_name: String,
}

/// What a part made in the editor starts as. Each is a complete, drawable part; every setting
/// can be changed afterwards like any other part's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewPart {
    /// A plain white particle that rises and fades.
    #[default]
    Basic,
    /// A soft, still glow that swells and fades.
    Glow,
    /// Fast sparks that fly out and fall.
    Sparks,
    /// Slow puffs that drift up, grow and fade.
    Smoke,
    /// A flat ring that grows on the floor.
    Ring,
}

impl EffMod {
    /// Name the edited file `rel`. What was copied from the file itself still is: a part added
    /// from another of its effects, an effect borrowed within it.
    pub fn set_source_rel(&mut self, rel: String) {
        let slashed = |path: &str| path.replace('\\', "/").to_lowercase();
        let own = slashed(&std::mem::replace(&mut self.source_rel, rel));
        let from = self
            .rosters
            .iter_mut()
            .flat_map(|roster| &mut roster.slots)
            .flat_map(|slot| {
                let textures = slot.textures.iter_mut().map(|texture| &mut texture.file);
                std::iter::once(&mut slot.source_file).chain(textures)
            })
            .chain(self.transplants.iter_mut().map(|op| &mut op.src_file_rel));
        for file in from {
            if !own.is_empty() && slashed(file) == own {
                file.clone_from(&self.source_rel);
            }
        }
    }

    /// How many effects differ from the file: a part's values or texture, the part list, or the
    /// timing. Counted by effect name, so an effect with all three is one.
    pub fn changed_effects(&self) -> usize {
        let name = |entry: &str, set: &str| {
            if entry.is_empty() {
                format!("set:{set}")
            } else {
                entry.to_lowercase()
            }
        };
        let mut names: std::collections::HashSet<String> = std::collections::HashSet::new();
        names.extend(
            self.authored
                .iter()
                .map(|e| name(&e.entry_name, &e.set_name)),
        );
        names.extend(
            self.rosters
                .iter()
                .map(|r| name(&r.entry_name, &r.set_name)),
        );
        names.extend(self.entry_edits.iter().map(|e| e.entry_name.to_lowercase()));
        names.extend(
            self.created
                .iter()
                .map(|e| name(&e.entry_name, &e.set_name)),
        );
        names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.authored.is_empty()
            && self.created.is_empty()
            && self.textures_new.is_empty()
            && self.transplants.is_empty()
            && self.textures.is_empty()
            && self.textures_added.is_empty()
            && self.textures_removed.is_empty()
            && self.models.is_empty()
            && self.rosters.is_empty()
            && self.entry_edits.is_empty()
    }
}

/// The emitter list one effect should end up with.
///
/// Declarative rather than a log of add/remove operations: each slot names an emitter of the
/// SOURCE set to clone, so applying the roster twice gives the same result as applying it once,
/// and a source eff that gained an emitter between sessions cannot shift the whole list by one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmitterRoster {
    pub set_name: String,
    /// The entry (kind) name that plays this set, for the UI and for carrier retargeting.
    #[serde(default)]
    pub entry_name: String,
    pub set_idx: usize,
    pub slots: Vec<EmitterSlot>,
}

/// One emitter in the result, and where its data comes from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EmitterSlot {
    /// Flat parent-first index of the SOURCE emitter this slot clones.
    pub source_idx: usize,
    /// Name of that source emitter, preferred over the index when both are available.
    #[serde(default)]
    pub source_name: String,
    /// Name this emitter carries in the result. A duplicate is renamed so that authored edits,
    /// which address emitters by name, can still tell the two apart.
    #[serde(default)]
    pub name: String,
    /// Nesting depth in the result: 0 is a root emitter, 1 a child of the slot above it.
    #[serde(default)]
    pub depth: u8,
    /// The emitter set the source emitter is in, when it is not this roster's own: a part added
    /// from another effect. Empty means this set, and `source_idx` indexes it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_set: String,
    /// The file that set is in, relative to the game folder: this roster's own for a part of
    /// another of its effects, `ef_common.eff` for a shared part. Empty means this roster's file.
    /// The part's textures, models and shaders come with it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_file: String,
    /// Textures it samples instead of its source's, for a part copied into another file after
    /// its texture was changed: the file it goes to need not have them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<SlotTexture>,
    /// A part made in the editor: it copies nothing, starts as this and gets a shader built
    /// from its settings. `source_idx` and the other sources are ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_part: Option<NewPart>,
}

/// A texture a copied part brings from another file than its source's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlotTexture {
    /// Which of the part's texture slots samples it, 0 to 2.
    pub slot: usize,
    pub name: String,
    /// The file it is in, relative to the game folder.
    pub file: String,
}

impl EmitterSlot {
    /// Whether this slot copies a part from another effect or file rather than from its own set.
    pub fn is_foreign(&self) -> bool {
        !self.source_set.is_empty() || !self.source_file.is_empty()
    }
}

/// Changes to what one effect entry SPAWNS — the eff header's side of an effect, as opposed to
/// the particle data the emitters carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntryEdit {
    /// The entry (kind) name, e.g. `kirby_dash`. Entries are addressed by name only: the entry
    /// table's order is not stable across a transplant, which appends to it.
    pub entry_name: String,
    /// Replacement primary emitter set. `None` leaves it alone; `Some("")` removes it.
    /// Multi-part entries commonly have no primary set because their content lives in variants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emitter_set: Option<String>,
    /// Replacement part list, each with its own start frame. `None` leaves the entry's parts
    /// alone; `Some(empty)` makes it a plain single-part effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variants: Option<Vec<VariantEdit>>,
    /// Replacement external model. `None` leaves it alone; `Some` with an empty name removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelEdit>,
}

/// One part of a multi-part effect: an emitter set, when it starts, and what it hangs off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VariantEdit {
    /// Frames after the effect begins before this part comes in.
    pub start_frame: u16,
    /// Emitter set this part plays, by name. Empty means "no set", which the format stores as 0.
    pub set_name: String,
    /// Bone the part attaches to. Empty keeps the effect's own attachment.
    #[serde(default)]
    pub bone: String,
}

/// The model an effect spawns alongside its particles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelEdit {
    /// Model name as the eff's model table spells it. Empty removes the model.
    pub name: String,
    /// The model's spawn condition byte.
    #[serde(default)]
    pub flag: u8,
}

/// One pool texture replaced by an image of the user's.
///
/// Keyed by texture NAME, not pool index: the carrier and the exported eff both rebuild their
/// pools (pruning drops everything unreferenced), so an index recorded against the editor's
/// view names a different texture by the time it is applied. Names survive that.
///
/// The PNG is referenced by path rather than embedded, so the project file stays small and a
/// rebuild picks up whatever the image file says now — edit it in your paint program, send
/// again, and the new pixels ship without re-importing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextureImport {
    pub texture_name: String,
    pub png_path: String,
    /// The PNG holds the texture's STORED channels rather than the editable form.
    ///
    /// Recorded per import because the two are not interchangeable: reading an editable image as
    /// raw (or the reverse) puts the shape in the wrong channel, which the game draws as a solid
    /// square. Defaults to false, so a project written before this field existed is read as
    /// editable — the only form there was.
    #[serde(default)]
    pub raw: bool,
}

/// One model of the file replaced by the user's own, read from its file each time the effect
/// file is written, as a replaced texture is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelImport {
    /// What parts name the model by.
    pub model_id: u64,
    pub name: String,
    /// The `.glb` or `.obj` put in its place. Empty from the editor means the file's own again.
    pub path: String,
}

/// A pool texture the user ADDED, on top of the ones the eff shipped with.
///
/// This is how one effect gets a texture of its own. A pool texture is shared by every emitter
/// that samples it, and the `ef_cmn_*` names are shared by dozens of effects inside a single eff,
/// so editing one to change a single effect changes all of them. Adding a private copy and
/// repointing just that emitter is the only way to alter one effect and leave the rest alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextureAddition {
    /// The new pool texture's name — unique within the eff.
    pub texture_name: String,
    /// The existing pool texture this one is shaped like: it supplies the format, the channel
    /// swizzle and the required dimensions, and the pixels too when `png_path` is empty.
    pub template_name: String,
    /// Pixels from this PNG. Empty means "an exact copy of `template_name`", which is a rename
    /// rather than a re-encode and so loses nothing.
    #[serde(default)]
    pub png_path: String,
    /// The PNG holds stored channels rather than the editable form. See [`TextureImport::raw`].
    #[serde(default)]
    pub raw: bool,
}

/// One emitter's edited authored fields. Names are stored alongside indices; appliers
/// prefer the name match and fall back to the index with a warning (dump-revision drift).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuthoredEdit {
    /// The EMITTER SET name (e.g. `P_KirbyDash`) — what `apply_authored` matches against
    /// `ptcl.emitter_list.emitter_sets[].name`.
    pub set_name: String,
    /// The ENTRY / KIND name (e.g. `kirby_dash`) — a DIFFERENT namespace: this is what the
    /// game spawns, what `TransplantOp::src_set_name` is resolved against (`entry_names`),
    /// and what an effect alias hashes. The two are related by
    /// `entries[i].emitter_set_id - 1 == set_idx`, not by position.
    ///
    /// Empty on projects saved before this field existed; callers that need a kind name must
    /// skip such edits rather than fall back to `set_name`, which would name a kind that does
    /// not exist and ship a carrier the game's loader can hang on.
    #[serde(default)]
    pub entry_name: String,
    pub set_idx: usize,
    pub emitter_name: String,
    pub emitter_idx: usize,
    pub fields: EmitterFieldEdits,
}

/// Absolute new values (pristine values are re-derivable from the source eff).
///
/// `attrs` is the general case and covers every field of the emitter; it is keyed by the stable
/// ids in [`eff_attrs`]. The named fields below it predate that table and are kept for
/// projects saved before it existed — the editor re-records them as `attrs` the first time it
/// loads such a project, and both paths are applied (named first, so `attrs` wins a tie).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EmitterFieldEdits {
    /// Attribute id → new value, e.g. `"emission.rate": 12.5`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub attrs: std::collections::BTreeMap<String, eff_attrs::AttrValue>,
    /// Sparse byte edits to emitter child sections. The section index disambiguates repeated
    /// magic values; the magic prevents a changed source file from applying bytes to the wrong
    /// section. Storing only changed offsets keeps projects small and avoids embedding source
    /// subsection blobs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subsections: Vec<SubsectionEdit>,
    /// The part's sections in order, when some were added, removed or made longer or shorter.
    /// [`Self::subsections`] are changes of the file's own, by their place in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<SectionSlot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emission_rate: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifetime: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emitter_scale: Option<[f32; 3]>,
    /// Color key rows: [r, g, b, time]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color0: Option<Vec<[f32; 4]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color1: Option<Vec<[f32; 4]>>,
    /// Alpha key rows: [value, time]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha0: Option<Vec<[f32; 2]>>,
    /// Pool texture NAME this emitter's `sampler0` should read instead of its original one.
    ///
    /// A name rather than the picker's index: the index is against the editor's view of the
    /// merged eff, and every path that ships these bytes rebuilds its own pool — the carrier
    /// prunes everything unreferenced, so indices there mean something else entirely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_name: Option<String>,
}

/// One section of a part: the file's own by its place in it, or one with data of its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SectionSlot {
    pub magic: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SubsectionEdit {
    pub index: usize,
    pub magic: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub bytes: std::collections::BTreeMap<usize, u8>,
}

impl EmitterFieldEdits {
    pub fn is_empty(&self) -> bool {
        self.attrs.is_empty()
            && self.subsections.is_empty()
            && self.sections.is_none()
            && self.emission_rate.is_none()
            && self.lifetime.is_none()
            && self.scale.is_none()
            && self.color_scale.is_none()
            && self.emitter_scale.is_none()
            && self.color0.is_none()
            && self.color1.is_none()
            && self.alpha0.is_none()
            && self.texture_name.is_none()
    }

    /// Number of edited fields (for the edit-tree badges).
    pub fn count(&self) -> usize {
        self.attrs.len()
            + self
                .subsections
                .iter()
                .map(|section| section.bytes.len())
                .sum::<usize>()
            + [
                self.sections.is_some(),
                self.emission_rate.is_some(),
                self.lifetime.is_some(),
                self.scale.is_some(),
                self.color_scale.is_some(),
                self.emitter_scale.is_some(),
                self.color0.is_some(),
                self.color1.is_some(),
                self.alpha0.is_some(),
                self.texture_name.is_some(),
            ]
            .iter()
            .filter(|b| **b)
            .count()
    }
}
/// Suffix used when the editor SUGGESTS a name for a transplanted entry.
///
/// This is a default for the name box only — the user may rename a transplant to anything,
/// so nothing downstream may depend on it. The plugin is told each transplant's real kind
/// mapping explicitly (`EffectAliasWire { from: hash(new_entry_name), to: donor }`), and
/// that is what makes an arbitrary name resolve in game. The plugin's suffix matching is
/// only an additive fallback, and it accepts the historical `_os` spelling too.
pub const TRANSPLANT_SUFFIX: &str = "_tp";

/// Prefix for the RUNTIME-ONLY clone of an edited fighter effect.
///
/// Authored edits cannot be applied to the fighter's own eff in a live match (its reparse
/// rebuilds from the resident buffer and never re-reads the file), so the edited entry is
/// cloned into the live carrier and the original kind is aliased onto the clone. That clone
/// needs a name, and it must live in a namespace the user can never reach:
///
///  * NOT the transplant suffix — transplants take ANY user-chosen name, so a user could
///    type the exact name the editor generated and the two would fight over one alias.
///  * Reserved: [`is_reserved_entry_name`] rejects it in the transplant name box, so the
///    collision is impossible by construction rather than merely unlikely.
///
/// This name never reaches an exported mod. On export the edits are applied to the fighter's
/// OWN eff under its ORIGINAL entry name (`rebuild_eff_bytes` → `apply_authored`); the clone
/// exists purely so the running game can be updated without a reload it does not support.
pub const EDIT_CLONE_PREFIX: &str = "vsnedit_";
/// Where the live carrier keeps a borrowed effect two characters have different versions of.
pub const EDIT_COPY_PREFIX: &str = "vsncopy_";

/// True if `name` is in a namespace Visionary reserves for its own generated entries.
///
/// Used to keep user-chosen transplant names out of the editor's internal namespace.
pub fn is_reserved_entry_name(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    name.starts_with(EDIT_CLONE_PREFIX) || name.starts_with(EDIT_COPY_PREFIX)
}

/// A TRANSPLANT: copy an emitter set from a donor eff into this fighter's eff, either
/// under a new entry name or replacing an existing entry in place.
///
/// `one_slot_slots` is the (optional) ONE-SLOT scoping layered on top of the transplant —
/// the transplant is the operation, the slot list narrows which costumes see it.
///
/// Was named `OneSlotOp` before the transplant/one-slot split. The struct name is invisible
/// to serde, but the renamed `one_slot_slots` field carries a `serde(alias)` for its old
/// on-disk name (`slots`) so projects saved before the split still load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransplantOp {
    pub new_entry_name: String,
    /// Donor .eff relative to the export root ("" = same file as the target).
    pub src_file_rel: String,
    pub src_set_name: String,
    pub src_set_idx: usize,
    /// ONE-SLOT scoping: costume slots this transplant applies to (0 = c00 …). Slot numbers
    /// are real costume indices and are NOT limited to 0–7 — added-costume mods use much
    /// larger ones. Empty = every costume: the transplant lands in the base
    /// ef_<fighter>.eff; otherwise it lands in ef_<fighter>_cXX.eff files, one per slot.
    /// Serialized as `slots` before the transplant/one-slot split.
    #[serde(default, alias = "slots", skip_serializing_if = "Vec::is_empty")]
    pub one_slot_slots: Vec<u8>,
    /// When set, the donor REPLACES this existing entry's emitter set(s) in place — every
    /// use switches, with no ACMD redirect needed — instead of being appended as a new
    /// entry. This is how a one-slot-scoped transplant is normally authored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace_entry: Option<String>,
}

impl TransplantOp {
    /// Whether both put an effect under the same name in their file.
    pub fn lands_on(&self, other: &Self) -> bool {
        let name = |op: &Self| {
            let name = op.replace_entry.as_ref().unwrap_or(&op.new_entry_name);
            name.to_lowercase()
        };
        name(self) == name(other)
    }
}

/// The game path (`effect/fighter/mario/ef_mario.eff`) an eff on disk stands for — what
/// [`EffMod::source_rel`] records and what export writes under the mod folder.
///
/// Relative to `root` when the file sits under it at a game path. Otherwise the path from its
/// last `effect` folder on, so an eff opened from a mod, a download or a project `romfs/` is
/// recorded the same way as the dump's copy. A bare `ef_<fighter>.eff` maps to that fighter's
/// path. Anything else keeps the full path, which export then refuses rather than writes:
/// an absolute `source_rel` once made `mod_dir.join` overwrite the user's own file.
pub fn eff_game_rel(path: &std::path::Path, root: Option<&std::path::Path>) -> String {
    use std::path::Component;
    let slashed = |p: &std::path::Path| p.to_string_lossy().replace('\\', "/");
    // Windows paths split on Linux too: a project travels between the two.
    let full = slashed(path);
    let path = std::path::Path::new(&full);
    let under_root = root
        .and_then(|root| path.strip_prefix(slashed(root)).ok())
        .filter(|rel| !rel.as_os_str().is_empty())
        .map(slashed);
    if let Some(rel) = &under_root {
        if rel.to_ascii_lowercase().starts_with("effect/") {
            return rel.clone();
        }
    }
    let parts: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if let Some(i) = parts
        .iter()
        .rposition(|p| p.eq_ignore_ascii_case("effect"))
        .filter(|i| i + 1 < parts.len())
    {
        return parts[i..].join("/");
    }
    if let Some(rel) = under_root {
        return rel;
    }
    let file = path
        .file_name()
        .map(|f| f.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if let Some(fighter) = file
        .strip_prefix("ef_")
        .and_then(|f| f.strip_suffix(".eff"))
        .filter(|f| !f.is_empty())
    {
        // ef_mario_c03.eff is a one-slot file of mario's, not a fighter named mario_c03.
        let fighter = match fighter.rsplit_once("_c") {
            Some((name, slot))
                if !name.is_empty()
                    && slot.len() == 2
                    && slot.bytes().all(|b| b.is_ascii_digit()) =>
            {
                name
            }
            _ => fighter,
        };
        return format!("effect/fighter/{fighter}/{file}");
    }
    full
}

/// True when `source_rel` is a relative game path that stays inside whatever folder it is
/// joined to: no drive, no root, no `..`. Export writes nothing for any other value.
pub fn is_mod_relative(source_rel: &str) -> bool {
    !source_rel.is_empty()
        && !source_rel.contains(':')
        && !source_rel.starts_with(['/', '\\'])
        && !source_rel.split(['/', '\\']).any(|part| part == "..")
}

/// "effect/fighter/mario/ef_mario.eff" → "mario"; falls back to the file stem.
pub fn fighter_from_source_rel(source_rel: &str) -> String {
    let parts: Vec<&str> = source_rel.split('/').collect();
    if let Some(pos) = parts.iter().position(|p| *p == "fighter") {
        if let Some(name) = parts.get(pos + 1) {
            return (*name).to_string();
        }
    }
    std::path::Path::new(source_rel)
        .file_stem()
        .map(|s| s.to_string_lossy().trim_start_matches("ef_").to_string())
        .unwrap_or_else(|| source_rel.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Edited chip counts effects, whatever changed in them, once each: a part list or a
    /// timing change alone counts, and an effect with every kind of change is one.
    #[test]
    fn changed_effects_count_each_effect_once() {
        let edit = |entry: &str| AuthoredEdit {
            set_name: format!("P_{entry}"),
            entry_name: entry.into(),
            set_idx: 0,
            emitter_name: "em0".into(),
            emitter_idx: 0,
            fields: Default::default(),
        };
        let roster = |entry: &str| EmitterRoster {
            set_name: format!("P_{entry}"),
            entry_name: entry.into(),
            set_idx: 0,
            slots: Vec::new(),
        };
        let timing = |entry: &str| EntryEdit {
            entry_name: entry.into(),
            emitter_set: None,
            variants: None,
            model: None,
        };
        let eff = EffMod {
            authored: vec![edit("a"), edit("a"), edit("b")],
            rosters: vec![roster("b"), roster("c")],
            entry_edits: vec![timing("a"), timing("d")],
            ..Default::default()
        };
        assert_eq!(eff.changed_effects(), 4);
        assert_eq!(EffMod::default().changed_effects(), 0);
    }
}
