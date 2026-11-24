//! Extra current-occupant proposal work for explicitly opted-in settled intake.
//! No accepted station, native pose, ownership token or route permission changes.
use super::*;

pub const MAX_STATION_MATCHING_OPERATIONS: usize = 4_194_304;
pub const MAX_STATION_MATCHING_SCRATCH_BYTES: usize = 256 * 1024;
const MAX_STATIONS: usize = 128;
const MAX_CIRCLES: usize = 128;
const MAX_RECTANGLES: usize = 128;
type Refusal = &'static str;

#[derive(Clone, Debug)]
pub struct StationMatchingBudget { remaining: usize, used: usize, scratch: usize }
impl Default for StationMatchingBudget {
    fn default() -> Self { Self::with_limit(MAX_STATION_MATCHING_OPERATIONS) }
}
impl StationMatchingBudget {
    pub fn with_limit(limit: usize) -> Self {
        Self { remaining: limit.min(MAX_STATION_MATCHING_OPERATIONS), used: 0, scratch: 0 }
    }
    pub fn used(&self) -> usize { self.used }
    pub fn remaining(&self) -> usize { self.remaining }
    pub fn scratch_capacity_bytes(&self) -> usize { self.scratch }
    pub(crate) fn charge(&mut self, count: usize) -> Result<(), Refusal> {
        if count > self.remaining {
            self.used += self.remaining; self.remaining = 0;
            return Err("matching_work_budget");
        }
        self.remaining -= count; self.used += count; Ok(())
    }
    pub(crate) fn capacity(&mut self, bytes: usize) -> Result<(), Refusal> {
        if bytes > MAX_STATION_MATCHING_SCRATCH_BYTES { return Err("matching_storage_budget"); }
        self.scratch = self.scratch.max(bytes); Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct StationMatchingSiteReport {
    pub support: UnitId,
    pub status: &'static str,
    pub changed_bindings: usize,
    pub operations: usize,
    pub scratch_capacity_bytes: usize,
    pub reason: Option<&'static str>,
}
#[derive(Clone, Debug, Serialize)]
pub struct StationMatchingSummary {
    pub operations: usize,
    pub remaining_operations: usize,
    pub scratch_capacity_bytes: usize,
    pub sites: Vec<StationMatchingSiteReport>,
}

struct Geometry<'a> {
    service: TerrainService<'a>,
    bodies: Shapes,
    catalog_rectangles: Vec<Rect>,
    classes: Vec<&'a str>,
    class_cells: Vec<usize>,
    arrival: Region,
}
impl<'a> Geometry<'a> {
    fn new(s: &'a ActorSnapshot, stations: &[FormationStation], arrival: Region,
           work: &mut StationMatchingBudget) -> Result<Self, Refusal> {
        let n = stations.len();
        if n == 0 || n > MAX_STATIONS || s.units.len() > 4096 || s.contacts.len() > 128
            || s.profiles.len() > 4096 { return Err("matching_input_capacity"); }
        let inventory = s.known_static_blockers.as_ref().ok_or("matching_static_unknown")?;
        let BlockerInventory::Known { blockers } = &inventory.inventory else { return Err("matching_static_unknown"); };
        // Check bounds before calling the existing complete shape collector.
        // Never truncate a union into completeness. Fixed catalog rectangles
        // supplement the exact native rectangles as in measure_path_shapes.
        if blockers.len() > MAX_RECTANGLES { return Err("matching_shape_capacity"); }
        work.charge(64 * (s.units.len() + s.contacts.len() + blockers.len() + 1))?;
        let mut circles = 0usize;
        let mut fixed = 0usize;
        let mut catalog_count = 0usize;
        for u in &s.units {
            if u.health <= 0. { continue; }
            let p = s.profiles.get(&u.definition).ok_or("matching_profile_unknown")?;
            if u.role != p.role || !u.position.finite() || !u.health.is_finite()
                || !p.combat.radius.is_finite() || p.combat.radius <= 0.
                || u.definition.len() > 128 { return Err("matching_body_unknown"); }
            circles += 1;
            fixed += usize::from(matches!(p.role, UnitRole::Factory | UnitRole::Structure)
                || p.role == UnitRole::Builder && p.speed == 0.);
            catalog_count += usize::from(matches!(u.role, UnitRole::Factory | UnitRole::Structure));
        }
        for c in s.current_contacts() {
            let p = s.profile_for_contact(c).ok_or("matching_contact_unknown")?;
            if !c.position.finite() || !c.position_error.is_finite() || c.position_error < 0.
                || !p.combat.radius.is_finite() || p.combat.radius <= 0. {
                return Err("matching_contact_unknown");
            }
            circles += 1;
            fixed += usize::from(matches!(p.role, UnitRole::Factory | UnitRole::Structure)
                || p.role == UnitRole::Builder && p.speed == 0.);
            catalog_count += usize::from(matches!(p.role, UnitRole::Factory | UnitRole::Structure));
        }
        let rectangles = blockers.len() + fixed + catalog_count;
        if circles > MAX_CIRCLES || rectangles > MAX_RECTANGLES { return Err("matching_shape_capacity"); }
        // Includes conservative BTreeMap-node/allocator capacity, both complete
        // shape representations, filtered circles, tri-state cache, metadata,
        // assignment arrays and staged <=128-byte definitions. Capacity, not RSS.
        work.capacity(128 * 1024 + n * n + n * (std::mem::size_of::<FormationStation>() + 320)
            + (circles + rectangles) * 64)?;
        // Existing shape collection validates exact own occupancy with nested
        // own-unit lookup scans. Reserve that entire bound BEFORE collection.
        work.charge(8 * s.units.len() * fixed + 16 * (circles + rectangles + 1))?;
        let bodies = shapes(s, &BTreeSet::new()).ok_or("matching_complete_shapes_unknown")?;
        if bodies.circles.len() > MAX_CIRCLES || bodies.rectangles.len() + catalog_count > MAX_RECTANGLES {
            return Err("matching_shape_capacity");
        }
        let mut catalog_rectangles = Vec::with_capacity(catalog_count);
        for u in s.units.iter().filter(|u| u.health > 0. && matches!(u.role, UnitRole::Factory | UnitRole::Structure)) {
            let p = &s.profiles[&u.definition];
            let f = p.combat.static_footprint.filter(|f| f.valid()).ok_or("matching_catalog_footprint_unknown")?;
            let (hx, hz) = f.half_extents(Orientation::UnionOfCardinals);
            catalog_rectangles.push(Rect { min: Point2::new(u.position.x-hx, u.position.z-hz),
                max: Point2::new(u.position.x+hx, u.position.z+hz) });
        }
        // Current static contacts with no exact native anchor are rejected by
        // the shared complete-shapes collector; they are never silently absent.
        let terrain = s.known_terrain.as_ref().ok_or("matching_terrain_unknown")?;
        if terrain.passability.len() > 32 || terrain.metal_nodes.len() > 4096 {
            return Err("matching_terrain_capacity");
        }
        work.charge(terrain.passability.len()+8)?;
        let cells = terrain.passability.iter().try_fold(terrain.heights.values.len(), |sum, p|
            sum.checked_add(p.passable.len())).ok_or("matching_terrain_capacity")?;
        if cells > 2_097_152 { return Err("matching_terrain_capacity"); }
        work.charge(4 * cells + 8 * terrain.passability.len() * terrain.passability.len()
            + 16 * terrain.metal_nodes.len() + 16)?;
        let service = terrain.service().map_err(|_| "matching_terrain_unknown")?;
        work.charge(16 * n * (s.units.len() + terrain.passability.len() + 1))?;
        let mut classes = Vec::with_capacity(n);
        let mut class_cells = Vec::with_capacity(n);
        for station in stations {
            if !body_matches(s, station) { return Err("matching_member_unknown"); }
            let class = s.own_movement_classes.get(&station.unit).ok_or("matching_class_unknown")?;
            if class.len() > 128 { return Err("matching_class_unknown"); }
            let layer = terrain.passability.iter().find(|p| p.movement_class == *class).ok_or("matching_class_unknown")?;
            classes.push(class.as_str()); class_cells.push(layer.passable.len());
        }
        Ok(Self { service, bodies, catalog_rectangles, classes, class_cells, arrival })
    }
    fn edge(&self, stations: &[FormationStation], cell: usize, unit: usize,
            work: &mut StationMatchingBudget) -> Result<bool, Refusal> {
        let at = stations[cell].position;
        let p = &stations[unit];
        // Reserve filtering/copy, validation, each complete fixed geometry
        // comparison and worst-case selected-layer point mask scans first.
        work.charge(128 + 12 * (self.bodies.circles.len() + self.bodies.rectangles.len()
            + self.catalog_rectangles.len()) + self.class_cells[unit])?;
        if at.distance(self.arrival.center) + p.radius + STATION_TOLERANCE > self.arrival.radius + 0.01 {
            return Ok(false);
        }
        let own_index = *self.bodies.own_circles.get(&p.unit).ok_or("matching_own_body_unknown")?;
        let mut circles = Vec::with_capacity(self.bodies.circles.len());
        for (i, body) in self.bodies.circles.iter().enumerate() {
            if i != own_index { circles.push(*body); }
        }
        let path = [at, at];
        let physical = shape::evaluate_path(&path, p.radius, &self.bodies.rectangles, &circles, None, 0, 0)
            .admission_clear().ok_or("matching_physical_unknown")?;
        if !physical { return Ok(false); }
        let catalog = shape::evaluate_path(&path, p.radius, &self.catalog_rectangles, &[], None, 0, 0)
            .admission_clear().ok_or("matching_catalog_shape_unknown")?;
        if !catalog { return Ok(false); }
        self.service.passable(self.classes[unit], at, p.radius).map_err(|_| "matching_terrain_unknown")?
            .ok_or("matching_terrain_unknown")
    }
}

fn match_edges<F>(n: usize, work: &mut StationMatchingBudget, mut predicate: F) -> Result<Vec<usize>, Refusal>
where F: FnMut(usize, usize, &mut StationMatchingBudget) -> Result<bool, Refusal> {
    if n == 0 || n > MAX_STATIONS { return Err("matching_member_capacity"); }
    work.charge(n*n + 8*n)?;
    let mut cache = vec![-1_i8; n*n];
    let mut edge = |cell: usize, unit: usize, budget: &mut StationMatchingBudget| -> Result<bool, Refusal> {
        budget.charge(1)?;
        let key = cell*n+unit;
        if cache[key] < 0 { cache[key] = i8::from(predicate(cell, unit, budget)?); }
        Ok(cache[key] == 1)
    };
    let mut valid = Vec::with_capacity(n);
    for i in 0..n { work.charge(1)?; valid.push(edge(i, i, work)?); }
    if valid.iter().all(|v| *v) { return Ok((0..n).collect()); }
    let mut assignment = vec![usize::MAX; n];
    let mut used = vec![false; n];
    for cell in 0..n {
        work.charge(1)?;
        if valid[cell] { continue; }
        let mut candidate = None;
        for unit in 0..n {
            work.charge(1)?;
            if edge(cell, unit, work)? {
                if candidate.is_some() { return Err("matching_nonunique_occupied_cell"); }
                candidate = Some(unit);
            }
        }
        let unit = candidate.ok_or("matching_occupied_cell_unavailable")?;
        if used[unit] { return Err("matching_forced_occupant_conflict"); }
        assignment[cell] = unit; used[unit] = true;
    }
    for cell in 0..n {
        work.charge(1)?;
        if assignment[cell] == usize::MAX && !used[cell] && edge(cell, cell, work)? {
            assignment[cell] = cell; used[cell] = true;
        }
    }
    for (cell, assigned) in assignment.iter_mut().enumerate() {
        work.charge(1)?;
        if *assigned != usize::MAX { continue; }
        for (unit, is_used) in used.iter_mut().enumerate() {
            work.charge(1)?;
            if !*is_used && edge(cell, unit, work)? {
                *assigned = unit; *is_used = true; break;
            }
        }
        if *assigned == usize::MAX { return Err("matching_displaced_cell_unavailable"); }
    }
    for (cell, unit) in assignment.iter().copied().enumerate() {
        work.charge(1)?;
        if !edge(cell, unit, work)? { return Err("matching_final_edge_invalid"); }
    }
    Ok(assignment)
}

/// Extra opt-in wrapper: the shared legacy layout implementation stays exact.
/// Repair refusal returns the old proposal; only independent full-route
/// assessment may call either proposal clear. No accepted destination mutates.
pub fn support_layout_current_occupants(s: &ActorSnapshot, cohort: &[UnitId], support: UnitId,
    spacing: f32, work: &mut StationMatchingBudget)
    -> Result<(Region, Vec<FormationStation>, StationMatchingSiteReport), CoreError> {
    let (region, old) = support_layout(s, cohort, support, spacing)?;
    let(named,report)=repair_named(s,region,old,support,spacing,work);
    Ok((region,named,report))
}

/// Repair an already generated candidate only, before destination acceptance.
/// The caller keeps the original site on None; this does not create authority.
pub(crate) fn repair_site_current_occupants(s:&ActorSnapshot,site:&crate::armed_refuge::RefugeSite,
    spacing:f32,work:&mut StationMatchingBudget)->(Option<Vec<FormationStation>>,StationMatchingSiteReport){
    let before=work.used();
    let old=(||->Result<Vec<FormationStation>,Refusal>{
        let n=site.stations.len();
        if n==0||n>MAX_STATIONS||s.units.len()>4096{return Err("matching_input_capacity");}
        work.charge(256*n+16*n*(s.units.len()+1))?;
        work.capacity(16*1024+n*(std::mem::size_of::<FormationStation>()+128))?;
        let mut named=Vec::with_capacity(n);
        for p in &site.stations{
            let u=s.own(p.unit).ok_or("matching_member_unknown")?;
            if u.definition.len()>128{return Err("matching_definition_capacity");}
            named.push(FormationStation{unit:p.unit,definition:u.definition.clone(),radius:p.radius,position:p.position});
        }
        Ok(named)
    })();
    match old{
        Ok(old)=>{
            let(named,mut report)=repair_named(s,site.arrival,old,site.support,spacing,work);
            report.operations=work.used()-before;
            let replacement=(report.status=="matched").then_some(named);
            (replacement,report)
        },
        Err(reason)=>(None,StationMatchingSiteReport{support:site.support,status:"repair_unavailable",
            changed_bindings:0,operations:work.used()-before,scratch_capacity_bytes:work.scratch_capacity_bytes(),reason:Some(reason)}),
    }
}

fn repair_named(s:&ActorSnapshot,region:Region,old:Vec<FormationStation>,support:UnitId,spacing:f32,
    work:&mut StationMatchingBudget)->(Vec<FormationStation>,StationMatchingSiteReport){
    let before = work.used();
    let repaired = (|| -> Result<Option<Vec<FormationStation>>, Refusal> {
        let geometry = Geometry::new(s, &old, region, work)?;
        let assignment = match_edges(old.len(), work, |cell, unit, budget| geometry.edge(&old, cell, unit, budget))?;
        work.charge(8 * old.len() + 16 * old.len() * old.len())?;
        if assignment.iter().enumerate().all(|(cell, unit)| cell == *unit) { return Ok(None); }
        let shape_count=geometry.bodies.circles.len()+geometry.bodies.rectangles.len();
        // Do not retain the complete matching shape scratch while the final
        // original targets_clear collector constructs its own bounded view.
        drop(geometry);
        let mut named = Vec::with_capacity(old.len());
        for (cell, unit) in assignment.into_iter().enumerate() {
            let p = &old[unit];
            named.push(FormationStation { unit: p.unit, definition: p.definition.clone(), radius: p.radius,
                position: old[cell].position });
        }
        named.sort_by_key(|p| p.unit);
        if !valid_contract(region, &named, spacing, STATION_TOLERANCE, MAX_SETTLE_SPEED) {
            return Err("matching_final_contract_invalid");
        }
        // The original full fixed-target predicate is already stronger for
        // every cell at largest radius/all classes. Revalidate it on the actual
        // new unit radii/definitions, reserving its nested lookup/validation work.
        let terrain = s.known_terrain.as_ref().ok_or("matching_terrain_unknown")?;
        let cells = terrain.passability.iter().map(|p| p.passable.len()).sum::<usize>() + terrain.heights.values.len();
        work.charge(64 * (s.units.len() + s.contacts.len() + 1) + 16 * old.len() * (s.units.len()+1)
            + 8 * s.units.len() * s.units.len() + (4 + old.len()) * cells
            + old.len() * (32 + 4 * shape_count))?;
        if !targets_clear(s, &named) { return Err("matching_final_targets_unknown_or_blocked"); }
        Ok(Some(named))
    })();
    let (named, status, changed, reason) = match repaired {
        Ok(Some(named)) => {
            let count = named.iter().zip(&old).filter(|(a,b)| a.position != b.position).count();
            (named, "matched", count, None)
        }
        Ok(None) => (old, "unchanged", 0, None),
        Err(reason) => (old, "repair_unavailable", 0, Some(reason)),
    };
    (named, StationMatchingSiteReport { support, status, changed_bindings: changed,
        operations: work.used()-before, scratch_capacity_bytes: work.scratch_capacity_bytes(), reason })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source53() -> (ActorSnapshot, Vec<UnitId>) {
        let v:serde_json::Value=serde_json::from_str(include_str!("../../tests/fixtures/refuge-roadmap-53-v1.json")).unwrap();
        (serde_json::from_value(v["snapshot"].clone()).unwrap(),serde_json::from_value(v["cohort"].clone()).unwrap())
    }
    fn allowed(rows: &[Vec<usize>], work: &mut StationMatchingBudget) -> Result<Vec<usize>, Refusal> {
        match_edges(rows.len(), work, |cell, unit, b| {
            b.charge(rows[cell].len()+1)?; Ok(rows[cell].contains(&unit))
        })
    }
    #[test]
    fn current_occupant_matching_preserves_clear_legacy_edges_and_only_displaces_forced_unit() {
        assert_eq!(allowed(&[vec![0,1,2],vec![0,1,2],vec![0,1,2]], &mut Default::default()).unwrap(), vec![0,1,2]);
        assert_eq!(allowed(&[vec![1],vec![0,1,2],vec![0,2]], &mut Default::default()).unwrap(), vec![1,0,2]);
    }
    #[test]
    fn current_occupant_matching_never_assumes_peer_vacancy_or_resolves_ambiguous_cells() {
        assert_eq!(allowed(&[vec![],vec![0,1]], &mut Default::default()).unwrap_err(), "matching_occupied_cell_unavailable");
        assert_eq!(allowed(&[vec![1,2],vec![0,1,2],vec![0,1,2]], &mut Default::default()).unwrap_err(), "matching_nonunique_occupied_cell");
        assert_eq!(allowed(&[vec![2],vec![2],vec![0,1,2]], &mut Default::default()).unwrap_err(), "matching_forced_occupant_conflict");
    }
    #[test]
    fn current_occupant_matching_unknown_edges_never_become_clear_or_partial_mapping() {
        let mut b=StationMatchingBudget::default();
        assert_eq!(match_edges(2,&mut b,|_,_,_|Err("supplied_unknown")).unwrap_err(),"supplied_unknown");
        assert_eq!(allowed(&[vec![1],vec![1]],&mut Default::default()).unwrap_err(),"matching_displaced_cell_unavailable");
    }
    #[test]
    fn current_occupant_matching_reserves_work_and_storage_before_new_collection() {
        let mut b=StationMatchingBudget::with_limit(0);let mut called=false;
        assert_eq!(match_edges(2,&mut b,|_,_,_|{called=true;Ok(true)}).unwrap_err(),"matching_work_budget");
        assert!(!called);assert_eq!(b.remaining(),0);
        assert!(b.capacity(MAX_STATION_MATCHING_SCRATCH_BYTES).is_ok());
        assert_eq!(b.capacity(MAX_STATION_MATCHING_SCRATCH_BYTES+1),Err("matching_storage_budget"));
        assert_eq!(b.scratch_capacity_bytes(),MAX_STATION_MATCHING_SCRATCH_BYTES);
        assert_eq!(match_edges(129,&mut Default::default(),|_,_,_|Ok(true)).unwrap_err(),"matching_member_capacity");
    }
    #[test]
    fn current_occupant_matching_budget_is_shared_and_cannot_renew_between_sites() {
        let mut b=StationMatchingBudget::with_limit(20);allowed(&[vec![0]],&mut b).unwrap();
        let used=b.used();assert!(allowed(&[vec![1],vec![0,1]],&mut b).is_err());
        assert!(b.used()>=used);assert_eq!(b.remaining(),0);
        let used=b.used();assert!(allowed(&[vec![0]],&mut b).is_err());assert_eq!(b.used(),used);
    }
    #[test]
    fn current_occupant_zero_extra_credit_retains_legacy_proposal_without_claiming_clear() {
        let(s,ids)=source53();let support=UnitId(4294967349);
        let legacy=support_layout(&s,&ids,support,96.).unwrap();
        let(actual,named,report)=support_layout_current_occupants(&s,&ids,support,96.,&mut StationMatchingBudget::with_limit(0)).unwrap();
        assert_eq!((actual,named),legacy);assert_eq!(report.status,"repair_unavailable");
        assert_eq!(report.reason,Some("matching_work_budget"));assert_eq!(report.changed_bindings,0);
    }
    #[test]
    fn current_occupant_actual_radius_and_cells_follow_named_unit_without_mutating_pose() {
        let(s,ids)=source53();let before=serde_json::to_value(&s).unwrap();let support=UnitId(4294967349);
        let(region,old)=support_layout(&s,&ids,support,96.).unwrap();
        let(actual,named,report)=support_layout_current_occupants(&s,&ids,support,96.,&mut Default::default()).unwrap();
        assert_eq!(region,actual);assert_eq!(report.status,"matched");assert_eq!(report.changed_bindings,4);
        let cells=|v:&Vec<FormationStation>|v.iter().map(|p|(p.position.x.to_bits(),p.position.z.to_bits())).collect::<BTreeSet<_>>();
        assert_eq!(cells(&old),cells(&named));assert_eq!(named.len(),53);
        for p in &named{let own=s.own(p.unit).unwrap();assert_eq!(p.definition,own.definition);assert_eq!(p.radius,s.profiles[&own.definition].combat.radius);}
        assert_eq!(serde_json::to_value(&s).unwrap(),before);
        // Shared public/off layout remains exact even after the opt-in wrapper.
        assert_eq!(support_layout(&s,&ids,support,96.).unwrap(),(region,old));
    }
    #[test]
    fn current_occupant_shape_capacity_never_truncates_inventory_into_clear() {
        let(mut s,ids)=source53();let inventory=std::sync::Arc::make_mut(s.known_static_blockers.as_mut().unwrap());
        inventory.inventory=BlockerInventory::Known{blockers:(0..129).map(|_|crate::static_blockers::PublicBlocker{
            min:Point2::new(10.,10.),max:Point2::new(11.,11.),blocks_movement:false,crushable:false}).collect()};
        let legacy=support_layout(&s,&ids,UnitId(4294967349),96.).unwrap();
        let(region,named,report)=support_layout_current_occupants(&s,&ids,UnitId(4294967349),96.,&mut Default::default()).unwrap();
        assert_eq!((region,named),legacy);assert_eq!(report.reason,Some("matching_shape_capacity"));
        assert_eq!(report.status,"repair_unavailable");
    }
    #[test]
    fn current_occupant_unknown_static_facts_do_not_produce_a_repaired_proposal() {
        let(mut s,ids)=source53();s.own_static_occupancy.clear();
        assert!(support_layout_current_occupants(&s,&ids,UnitId(4294967349),96.,&mut Default::default()).is_err());
    }
}
