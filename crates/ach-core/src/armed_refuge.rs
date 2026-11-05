//! Actor-legal static armed-support selection. Coverage is nominal geometry;
//! readiness is a fresh adapter assertion, never inferred from DPS or a role.
use crate::*;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DefinitionWeapon {
    pub index: usize,
    pub range: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ArmedDefinitionTable {
    pub catalog_sha256: String,
    /// Empty means explicitly no eligible ordinary ground-damage weapon;
    /// absent means facts missing. Manual/stockpile/unknown mounts are omitted.
    pub definitions: BTreeMap<String, Vec<DefinitionWeapon>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ReadinessFact {
    pub unit: UnitId,
    pub definition: String,
    pub weapon: usize,
    pub observed_at: Tick,
    pub expires: Tick,
    /// Adapter established ordinary reload/ammo/resource/order availability.
    /// This does not assert visibility, bearing, line of fire or future survival.
    pub ready: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefugeRoute {
    KnownClear,
    Blocked,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefugeStation {
    pub unit: UnitId,
    pub position: Point2,
    pub radius: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct RefugeSite {
    pub support: UnitId,
    pub arrival: Region,
    pub entry: Point2,
    pub stations: Vec<RefugeStation>,
    /// Set by the existing terrain service adapter, never by coverage geometry.
    pub route: RefugeRoute,
}
#[derive(Clone, Debug, PartialEq)]
pub struct RefugeRequest {
    pub mission: MissionKey,
    pub roster_revision: u64,
    pub observed_at: Tick,
    pub evidence_expires: Tick,
    pub withdrawing: Vec<UnitId>,
    pub sites: Vec<RefugeSite>,
    pub spacing: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoUsefulSupport {
    NoArmedFriendly,
    ArmedButUncovered,
    CapacityInsufficient,
    RouteBlocked,
    FactsMissing,
    ReadinessUnknown,
    MobileReliefUnavailable,
}
#[derive(Clone, Debug, PartialEq)]
pub struct RefugeCandidate {
    pub support: UnitId,
    pub failure: Option<NoUsefulSupport>,
    pub margin: Option<f32>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ArmedRefugeAssessment {
    pub mission: MissionKey,
    pub roster_revision: u64,
    pub observed_at: Tick,
    pub evidence_expires: Tick,
    pub candidates: Vec<RefugeCandidate>,
    /// Index into the original request's sites. Applying this requires a fresh,
    /// acknowledged parent destination revision of the same full-roster mission.
    pub recommended: Option<usize>,
    pub no_useful_support: Option<NoUsefulSupport>,
    pub exposure_unknown: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefugeError {
    InvalidFacts,
    UnsupportedTable,
}

impl ArmedDefinitionTable {
    /// Reads the existing offline export and checks its declared catalog pin.
    /// The caller authenticates the table bytes; this is not a signature or a
    /// claim that the catalog's declared facts match the running engine.
    pub fn from_export_json(
        json: &str,
        expected_catalog_sha256: &str,
    ) -> Result<Self, RefugeError> {
        #[derive(Deserialize)]
        struct Pin {
            sha256: String,
        }
        #[derive(Deserialize)]
        struct Source {
            catalog: Pin,
        }
        #[derive(Deserialize)]
        struct Weapon {
            index: usize,
            status: String,
            range: Option<f32>,
        }
        #[derive(Deserialize)]
        struct Definition {
            weapons: Vec<Weapon>,
            #[serde(default)]
            status: Option<String>,
            #[serde(default)]
            unsupported_or_unknown_weapon_facts: bool,
        }
        #[derive(Deserialize)]
        struct Export {
            format: String,
            schema_version: u32,
            source: Source,
            definitions: BTreeMap<String, Definition>,
        }
        let export: Export =
            serde_json::from_str(json).map_err(|_| RefugeError::UnsupportedTable)?;
        let hash = &export.source.catalog.sha256;
        if export.format != "ach-armed-definition-table"
            || export.schema_version != 1
            || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
            || hash != expected_catalog_sha256
            || export.definitions.len() > 4096
        {
            return Err(RefugeError::UnsupportedTable);
        }
        let mut definitions = BTreeMap::new();
        for (name, row) in export.definitions {
            if name.is_empty() || row.weapons.len() > 128 {
                return Err(RefugeError::UnsupportedTable);
            }
            let mut indices = BTreeSet::new();
            let mut eligible = vec![];
            let mut unknown =
                row.status.as_deref() == Some("unknown") || row.unsupported_or_unknown_weapon_facts;
            for weapon in row.weapons {
                if !indices.insert(weapon.index) {
                    return Err(RefugeError::UnsupportedTable);
                }
                match weapon.status.as_str() {
                    "eligible" => {
                        let range = weapon
                            .range
                            .filter(|r| r.is_finite() && *r > 0.)
                            .ok_or(RefugeError::UnsupportedTable)?;
                        eligible.push(DefinitionWeapon {
                            index: weapon.index,
                            range,
                        });
                    }
                    "rejected" => {}
                    "unknown" => unknown = true,
                    _ => return Err(RefugeError::UnsupportedTable),
                }
            }
            // Unknown-only definitions remain absent rather than becoming an
            // explicit unarmed rejection. Known eligible mounts still stand.
            if !eligible.is_empty() || !unknown {
                definitions.insert(name, eligible);
            }
        }
        Ok(Self {
            catalog_sha256: hash.clone(),
            definitions,
        })
    }
}

/// Everything about a request that does not need the map: identity, freshness, bounds, finite geometry. The route
/// adapter calls it BEFORE any search, so a malformed request costs no route work (ACH-1218). Pure.
pub fn validate_request(
    snapshot: &ActorSnapshot,
    request: &RefugeRequest,
) -> Result<(), RefugeError> {
    let ids: BTreeSet<_> = request.withdrawing.iter().copied().collect();
    if request.mission.id.0 == 0
        || request.mission.revision == 0
        || request.observed_at != snapshot.tick
        || request.evidence_expires <= snapshot.tick
        || ids.is_empty()
        || ids.len() != request.withdrawing.len()
        || ids.iter().any(|u| u.0 == 0)
        || request.sites.len() > 64
        || ids.len() > 128
        || !request.spacing.is_finite()
        || request.spacing < 0.
        || snapshot
            .units
            .iter()
            .map(|u| u.id)
            .collect::<BTreeSet<_>>()
            .len()
            != snapshot.units.len()
    {
        return Err(RefugeError::InvalidFacts);
    }
    for site in &request.sites {
        if !site.arrival.valid()
            || !site.entry.finite()
            || site.stations.len() > 128
            || site
                .stations
                .iter()
                .any(|s| !s.position.finite() || !s.radius.is_finite() || s.radius <= 0.)
        {
            return Err(RefugeError::InvalidFacts);
        }
    }
    Ok(())
}

pub fn assess_refuges(
    snapshot: &ActorSnapshot,
    table: &ArmedDefinitionTable,
    request: &RefugeRequest,
    readiness: &[ReadinessFact],
) -> Result<ArmedRefugeAssessment, RefugeError> {
    validate_request(snapshot, request)?;
    let ids: BTreeSet<_> = request.withdrawing.iter().copied().collect();
    let mut rows = vec![];
    for site in &request.sites {
        let mut row = RefugeCandidate {
            support: site.support,
            failure: None,
            margin: None,
        };
        row.failure = (|| {
            let unit = snapshot
                .own(site.support)
                .ok_or(NoUsefulSupport::NoArmedFriendly)?;
            if ids.contains(&unit.id)
                || !unit.active
                || !unit.health.is_finite()
                || unit.health <= 0.
                || !unit.max_health.is_finite()
                || unit.max_health <= 0.
                || unit.health > unit.max_health
                || !unit.position.finite()
            {
                return Err(NoUsefulSupport::NoArmedFriendly);
            }
            if unit.role == UnitRole::Combat {
                return Err(NoUsefulSupport::MobileReliefUnavailable);
            }
            if unit.role != UnitRole::Structure {
                return Err(NoUsefulSupport::NoArmedFriendly);
            }
            let weapons = table
                .definitions
                .get(&unit.definition)
                .ok_or(NoUsefulSupport::FactsMissing)?;
            if weapons.is_empty() {
                return Err(NoUsefulSupport::NoArmedFriendly);
            }
            if weapons
                .iter()
                .any(|w| !w.range.is_finite() || w.range <= 0.)
            {
                return Err(NoUsefulSupport::FactsMissing);
            }
            let ready_range = weapons
                .iter()
                .filter(|w| {
                    let facts: Vec<_> = readiness
                        .iter()
                        .filter(|r| {
                            r.unit == unit.id
                                && r.definition == unit.definition
                                && r.weapon == w.index
                        })
                        .collect();
                    facts.len() == 1
                        && facts[0].ready
                        && facts[0].observed_at == snapshot.tick
                        && facts[0].expires >= request.evidence_expires
                        && facts[0].expires > snapshot.tick
                })
                .map(|w| w.range)
                .max_by(f32::total_cmp)
                .ok_or(NoUsefulSupport::ReadinessUnknown)?;
            let margin =
                ready_range - unit.position.distance(site.arrival.center) - site.arrival.radius;
            row.margin = Some(margin);
            if margin < 0. || unit.position.distance(site.entry) > ready_range {
                return Err(NoUsefulSupport::ArmedButUncovered);
            }
            let stations: BTreeSet<_> = site.stations.iter().map(|s| s.unit).collect();
            if stations != ids
                || stations.len() != site.stations.len()
                || site.stations.iter().any(|s| {
                    s.position.distance(site.arrival.center) + s.radius > site.arrival.radius
                        || unit.position.distance(s.position) + s.radius > ready_range
                })
                || site.stations.iter().enumerate().any(|(i, a)| {
                    site.stations.iter().skip(i + 1).any(|b| {
                        a.position.distance(b.position) < request.spacing.max(a.radius + b.radius)
                    })
                })
            {
                return Err(NoUsefulSupport::CapacityInsufficient);
            }
            match site.route {
                RefugeRoute::KnownClear => Ok(()),
                RefugeRoute::Blocked => Err(NoUsefulSupport::RouteBlocked),
                RefugeRoute::Unknown => Err(NoUsefulSupport::FactsMissing),
            }
        })()
        .err();
        rows.push(row);
    }
    let recommended = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.failure.is_none())
        .max_by(|(ai, a), (bi, b)| {
            a.margin
                .unwrap_or(f32::NEG_INFINITY)
                .total_cmp(&b.margin.unwrap_or(f32::NEG_INFINITY))
                .then_with(|| bi.cmp(ai))
        })
        .map(|(index, _)| index);
    // Fixed diagnostic order; it does not silently choose an unarmed fallback.
    let no_useful_support = recommended.is_none().then(|| {
        [
            NoUsefulSupport::NoArmedFriendly,
            NoUsefulSupport::ArmedButUncovered,
            NoUsefulSupport::CapacityInsufficient,
            NoUsefulSupport::RouteBlocked,
            NoUsefulSupport::FactsMissing,
            NoUsefulSupport::ReadinessUnknown,
            NoUsefulSupport::MobileReliefUnavailable,
        ]
        .into_iter()
        .find(|reason| rows.iter().any(|r| r.failure == Some(*reason)))
        .unwrap_or(NoUsefulSupport::NoArmedFriendly)
    });
    Ok(ArmedRefugeAssessment {
        mission: request.mission,
        roster_revision: request.roster_revision,
        observed_at: snapshot.tick,
        evidence_expires: request.evidence_expires,
        candidates: rows,
        recommended,
        no_useful_support,
        exposure_unknown: true,
    })
}
