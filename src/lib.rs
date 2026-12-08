#![forbid(unsafe_code)]
//! SigmaOS-ab-boot-slot: A/B boot slot management.
//!
//! Android-style A/B slots with boot counting, inspired by
//! `bootctrl` HAL and systemd-boot's `+<tries>` entry suffixes.
//!
//! Layout under the slot root (`SIGMAOS_SLOT_ROOT`, default
//! `/boot/sigmaos/slots`):
//!
//!   <root>/a/slot.conf    — slot metadata (version, tries_left)
//!   <root>/b/slot.conf
//!   <root>/current        — symlink → a | b
//!
//! `slot.conf` keys: `version=`, `tries_left=`, `priority=`,
//! `status=good|bad|unknown`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Boot slot identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SlotId {
    A,
    B,
}

impl SlotId {
    /// Parse "a"/"b" (case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "a" => Some(Self::A),
            "b" => Some(Self::B),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
        }
    }

    /// The other slot.
    pub fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

impl fmt::Display for SlotId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Slot health status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotStatus {
    Unknown,
    Good,
    Bad,
}

impl SlotStatus {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "good" => Self::Good,
            "bad" => Self::Bad,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Good => "good",
            Self::Bad => "bad",
        }
    }
}

/// A boot slot's metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub id: SlotId,
    pub version: String,
    pub tries_left: u32,
    pub priority: u32,
    pub status: SlotStatus,
}

impl Slot {
    /// Create a fresh slot with defaults.
    pub fn new(id: SlotId, version: impl Into<String>) -> Self {
        Self {
            id,
            version: version.into(),
            tries_left: 3,
            priority: 0,
            status: SlotStatus::Unknown,
        }
    }
}

#[derive(Debug)]
pub enum SlotError {
    Io(std::io::Error),
    Invalid(String),
    NotFound(String),
}

impl fmt::Display for SlotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Invalid(m) => write!(f, "{m}"),
            Self::NotFound(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for SlotError {}

impl From<std::io::Error> for SlotError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

fn slot_dir(root: &Path, id: SlotId) -> PathBuf {
    root.join(id.name())
}

fn conf_path(root: &Path, id: SlotId) -> PathBuf {
    slot_dir(root, id).join("slot.conf")
}

/// Parse slot.conf content.
pub fn parse_slot_conf(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

/// Render slot metadata as slot.conf content.
pub fn render_slot_conf(s: &Slot) -> String {
    format!(
        "# SigmaOS A/B slot {}\nversion={}\ntries_left={}\npriority={}\nstatus={}\n",
        s.id,
        s.version,
        s.tries_left,
        s.priority,
        s.status.as_str()
    )
}

fn slot_from_conf(id: SlotId, map: &BTreeMap<String, String>) -> Slot {
    Slot {
        id,
        version: map.get("version").cloned().unwrap_or_default(),
        tries_left: map
            .get("tries_left")
            .and_then(|v| v.parse().ok())
            .unwrap_or(3),
        priority: map
            .get("priority")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        status: SlotStatus::parse(map.get("status").map(String::as_str).unwrap_or("")),
    }
}

/// Write slot.conf atomically.
fn write_conf(root: &Path, s: &Slot) -> Result<(), SlotError> {
    let dir = slot_dir(root, s.id);
    fs::create_dir_all(&dir)?;
    let path = conf_path(root, s.id);
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, render_slot_conf(s))?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

/// Create or update a slot.
pub fn set_slot(root: &Path, slot: &Slot) -> Result<(), SlotError> {
    write_conf(root, slot)
}

/// Read a slot; returns None if slot.conf doesn't exist.
pub fn get_slot(root: &Path, id: SlotId) -> Result<Option<Slot>, SlotError> {
    let path = conf_path(root, id);
    match fs::read_to_string(&path) {
        Ok(text) => Ok(Some(slot_from_conf(id, &parse_slot_conf(&text)))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(SlotError::Io(e)),
    }
}

/// Enumerate both slots (missing slots reported as absent).
pub fn list_slots(root: &Path) -> Result<(Option<Slot>, Option<Slot>), SlotError> {
    Ok((get_slot(root, SlotId::A)?, get_slot(root, SlotId::B)?))
}

/// Read the `current` symlink target ("a"/"b").
pub fn current_slot(root: &Path) -> Result<Option<SlotId>, SlotError> {
    let link = root.join("current");
    match fs::read_link(&link) {
        Ok(target) => {
            let name = target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            Ok(SlotId::parse(&name))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(SlotError::Io(e)),
    }
}

/// Atomically switch `current` to the given slot (symlink swap via
/// temp symlink + rename).
pub fn set_current(root: &Path, id: SlotId) -> Result<(), SlotError> {
    // Refuse to boot a slot that doesn't exist or is marked bad.
    match get_slot(root, id)? {
        Some(s) if s.status == SlotStatus::Bad => {
            return Err(SlotError::Invalid(format!("slot {id} is marked bad")));
        }
        None => {
            return Err(SlotError::NotFound(format!("slot {id} not initialized")));
        }
        _ => {}
    }
    let link = root.join("current");
    let tmp = root.join("current.tmp");
    let _ = fs::remove_file(&tmp);
    std::os::unix::fs::symlink(id.name(), &tmp)?;
    fs::rename(&tmp, &link)?;
    Ok(())
}

/// Decrement tries_left for a slot (called once per boot attempt).
pub fn decrement_tries(root: &Path, id: SlotId) -> Result<u32, SlotError> {
    let mut slot = get_slot(root, id)?
        .ok_or_else(|| SlotError::NotFound(format!("slot {id} has no slot.conf")))?;
    slot.tries_left = slot.tries_left.saturating_sub(1);
    write_conf(root, &slot)?;
    Ok(slot.tries_left)
}

/// Mark a slot good (commits the boot) or bad.
pub fn mark_slot(root: &Path, id: SlotId, good: bool) -> Result<(), SlotError> {
    let mut slot = get_slot(root, id)?
        .ok_or_else(|| SlotError::NotFound(format!("slot {id} has no slot.conf")))?;
    slot.status = if good {
        SlotStatus::Good
    } else {
        SlotStatus::Bad
    };
    if good {
        slot.tries_left = 0;
    }
    write_conf(root, &slot)
}

/// Bootctrl-style decision: which slot should boot next?
///
/// Rules (Android bootctrl-inspired):
///   - If current slot is Good or Unknown-with-tries → stay.
///   - If current slot is Bad or out of tries → switch to other
///     (unless the other is also bad/missing).
pub fn decide_next(root: &Path) -> Result<Option<SlotId>, SlotError> {
    let cur = current_slot(root)?;
    let (a, b) = list_slots(root)?;
    let get = |id: SlotId| match id {
        SlotId::A => a.clone(),
        SlotId::B => b.clone(),
    };
    let viable = |s: &Option<Slot>| {
        s.as_ref()
            .map(|s| {
                s.status != SlotStatus::Bad && (s.status == SlotStatus::Good || s.tries_left > 0)
            })
            .unwrap_or(false)
    };
    match cur {
        None => {
            // No current: pick first viable slot.
            for id in [SlotId::A, SlotId::B] {
                if viable(&get(id)) {
                    return Ok(Some(id));
                }
            }
            Ok(None)
        }
        Some(id) => {
            if viable(&get(id)) {
                return Ok(Some(id));
            }
            // Current is bad or exhausted — fall back to the other
            // slot if it's viable.
            let other = id.other();
            if viable(&get(other)) {
                Ok(Some(other))
            } else {
                // Nothing viable: stay on current rather than bricking.
                Ok(Some(id))
            }
        }
    }
}

/// The slot marked for the *running* boot, read from kernel cmdline
/// `sigmaos.slot=a|b` (falls back to `current` symlink).
pub fn booted_slot(root: &Path) -> Result<Option<SlotId>, SlotError> {
    if let Ok(cmdline) = fs::read_to_string("/proc/cmdline") {
        for tok in cmdline.split_whitespace() {
            if let Some(v) = tok.strip_prefix("sigmaos.slot=") {
                return Ok(SlotId::parse(v));
            }
        }
    }
    current_slot(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "sigmaos-abslot-test-{}-{}",
            tag,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn test_slot_conf_roundtrip() {
        let s = Slot {
            id: SlotId::B,
            version: "6.6.1-sigma".into(),
            tries_left: 2,
            priority: 1,
            status: SlotStatus::Good,
        };
        let text = render_slot_conf(&s);
        let map = parse_slot_conf(&text);
        let back = slot_from_conf(SlotId::B, &map);
        assert_eq!(back, s);
    }

    #[test]
    fn test_set_get_list() {
        let d = tmpdir("crud");
        set_slot(&d, &Slot::new(SlotId::A, "v1")).unwrap();
        set_slot(&d, &Slot::new(SlotId::B, "v2")).unwrap();
        let (a, b) = list_slots(&d).unwrap();
        assert_eq!(a.unwrap().version, "v1");
        assert_eq!(b.unwrap().version, "v2");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn test_current_symlink_and_decide() {
        let d = tmpdir("decide");
        set_slot(&d, &Slot::new(SlotId::A, "v1")).unwrap();
        let mut b = Slot::new(SlotId::B, "v2");
        b.status = SlotStatus::Good;
        set_slot(&d, &b).unwrap();

        // No current → picks first non-bad (A).
        assert_eq!(decide_next(&d).unwrap(), Some(SlotId::A));

        set_current(&d, SlotId::A).unwrap();
        assert_eq!(current_slot(&d).unwrap(), Some(SlotId::A));

        // A is Unknown but has tries left → stay on A.
        assert_eq!(decide_next(&d).unwrap(), Some(SlotId::A));

        // Mark A good → stay on A.
        mark_slot(&d, SlotId::A, true).unwrap();
        assert_eq!(decide_next(&d).unwrap(), Some(SlotId::A));

        // Mark A bad → switch to B.
        mark_slot(&d, SlotId::A, false).unwrap();
        assert_eq!(decide_next(&d).unwrap(), Some(SlotId::B));
        // Refuse to set current to bad slot.
        assert!(set_current(&d, SlotId::A).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn test_tries_decrement() {
        let d = tmpdir("tries");
        let mut s = Slot::new(SlotId::A, "v1");
        s.tries_left = 2;
        set_slot(&d, &s).unwrap();
        assert_eq!(decrement_tries(&d, SlotId::A).unwrap(), 1);
        assert_eq!(decrement_tries(&d, SlotId::A).unwrap(), 0);
        // saturates at 0
        assert_eq!(decrement_tries(&d, SlotId::A).unwrap(), 0);
        let _ = fs::remove_dir_all(&d);
    }
}
