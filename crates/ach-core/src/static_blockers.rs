//! Public static map blockers for physical path facts (ACH-1219).
//!
//! The native map records its initial feature occupancy (`CompiledMap::static_blockers`: trees, rocks, wrecks and
//! other features with a footprint). Those features are deliberately kept OUT of the passability masks because a trial
//! may crush, reclaim or destroy them, so a path through a "passable" cell centre can still run through one. The terrain
//! context therefore cannot say a route is physically clear. This module carries the missing facts and keeps three
//! inventory states apart, because they mean different things:
//! * `Unknown`: the adapter could not or would not enumerate them (overflow, unsupported map). Never clear.
//! * `Known` with no blockers: the map was enumerated and has none. Clear of THIS inventory.
//! * `Known` with blockers: a bounded, complete list. Each is a closed axis-aligned rectangle.
//!
//! Scope, stated once and repeated in every fact built from it: the inventory is the map's INITIAL feature occupancy.
//! A feature destroyed, crushed or reclaimed later still appears here (a "blocked" answer can be stale), and a wreck
//! created later never appears (a "clear" answer cannot see it). The inventory is a public, immutable map fact: no enemy
//! or dynamic entity state participates.
use crate::{CoreError, Point2};
use serde::{Deserialize, Serialize};

/// Hard bound on carried rectangles. Beyond it the adapter reports `Unknown`, never a truncated list.
pub const MAX_PUBLIC_BLOCKERS: usize = 4096;

pub const PUBLIC_BLOCKER_SCOPE: &str = "initial immutable map feature footprints; later destruction, crushing or reclaim is not observed and wrecks created later are not included";

/// One closed axis-aligned footprint, in absolute world units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicBlocker {
    pub min: Point2,
    pub max: Point2,
    /// The feature obstructs ground movement. A feature that only blocks fire is carried as false and never blocks a path.
    pub blocks_movement: bool,
    /// The feature may be crushed by a unit with enough crush strength. The mover's strength is not disclosed, so a
    /// crushable movement blocker is treated as blocking.
    pub crushable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum BlockerInventory {
    Unknown { reason: String },
    /// A complete, bounded list. An empty list is a KNOWN-EMPTY inventory, not an unknown one.
    Known { blockers: Vec<PublicBlocker> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InventoryKind {
    Unknown,
    KnownEmpty,
    BoundedComplete,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticBlockerInventory {
    pub schema_version: u32,
    pub map_size: Point2,
    pub inventory: BlockerInventory,
}

impl StaticBlockerInventory {
    pub fn unknown(map_size: Point2, reason: impl Into<String>) -> Self {
        Self {
            schema_version: 1,
            map_size,
            inventory: BlockerInventory::Unknown {
                reason: reason.into(),
            },
        }
    }
    pub fn known(map_size: Point2, blockers: Vec<PublicBlocker>) -> Self {
        Self {
            schema_version: 1,
            map_size,
            inventory: BlockerInventory::Known { blockers },
        }
    }
    pub fn kind(&self) -> InventoryKind {
        match &self.inventory {
            BlockerInventory::Unknown { .. } => InventoryKind::Unknown,
            BlockerInventory::Known { blockers } if blockers.is_empty() => InventoryKind::KnownEmpty,
            BlockerInventory::Known { .. } => InventoryKind::BoundedComplete,
        }
    }
    pub fn blockers(&self) -> &[PublicBlocker] {
        match &self.inventory {
            BlockerInventory::Known { blockers } => blockers,
            BlockerInventory::Unknown { .. } => &[],
        }
    }
    /// Deserialization bypasses constructors, so the adapter and the snapshot validator both call this.
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.schema_version != 1 || !self.map_size.finite() || self.map_size.x <= 0.0 || self.map_size.z <= 0.0 {
            return Err(CoreError::InvalidInput);
        }
        match &self.inventory {
            BlockerInventory::Unknown { reason } if reason.is_empty() || reason.len() > 256 => {
                Err(CoreError::InvalidInput)
            }
            BlockerInventory::Unknown { .. } => Ok(()),
            BlockerInventory::Known { blockers } => {
                if blockers.len() > MAX_PUBLIC_BLOCKERS {
                    return Err(CoreError::InvalidInput);
                }
                let valid = blockers.iter().all(|b| {
                    b.min.finite()
                        && b.max.finite()
                        && b.min.x >= 0.0
                        && b.min.z >= 0.0
                        && b.max.x > b.min.x
                        && b.max.z > b.min.z
                        && b.max.x <= self.map_size.x
                        && b.max.z <= self.map_size.z
                });
                if valid { Ok(()) } else { Err(CoreError::InvalidInput) }
            }
        }
    }
    /// Order-independent identity of the carried rectangles (FNV-1a over sorted exact bit patterns).
    pub fn content_hash(&self) -> u64 {
        let mut words: Vec<[u32; 6]> = self
            .blockers()
            .iter()
            .map(|b| {
                [
                    b.min.x.to_bits(),
                    b.min.z.to_bits(),
                    b.max.x.to_bits(),
                    b.max.z.to_bits(),
                    u32::from(b.blocks_movement),
                    u32::from(b.crushable),
                ]
            })
            .collect();
        words.sort_unstable();
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for row in words {
            for word in row {
                for byte in word.to_le_bytes() {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
        }
        hash
    }
}
