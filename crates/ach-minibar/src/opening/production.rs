//! Factory producers use the construction job's builder identity slot. Their
//! product becomes its frame; the factory's geometry is never a product site.
use super::*;
use minibar::EntityId;
use minibar::construction::FactoryState;

fn terminal(state: S) -> bool {
    matches!(state, S::Completed | S::Canceled | S::Lost | S::Rejected)
}

fn active_product(
    side: u8,
    expected: &str,
    owner: u8,
    definition: &str,
    active: bool,
) -> Result<bool, AdapterError> {
    if owner != side || definition != expected {
        return Err(err("released product does not match owned production job"));
    }
    Ok(active)
}

impl OpeningBridge {
    /// Register one queue request issued while this owned factory was idle.
    /// The caller must verify idle before dispatch; registration is not a native
    /// queue acknowledgment and cannot authorize adoption of existing work.
    pub fn register_production(
        &mut self,
        submission: ConstructionSubmission,
    ) -> Result<(), AdapterError> {
        let factory = submission.builder;
        let job = submission.job;
        if let Some(previous) = self.factory_jobs.get(&factory) {
            if !terminal(self.jobs[previous].state()) {
                return Err(err("factory already has an unresolved production job"));
            }
        }
        // Validate every generic identity/lease before changing the binding.
        self.register(submission)?;
        self.factory_jobs.insert(factory, job);
        Ok(())
    }

    /// Called after accepted queue command feedback and before placed/progress
    /// ingestion. Only an owned factory's matching item can establish a project.
    pub(super) fn capture_factories(
        &mut self,
        world: &World,
        tick: Tick,
    ) -> Result<(), AdapterError> {
        let bindings: Vec<_> = self.factory_jobs.iter().map(|(&f, &j)| (f, j)).collect();
        for (factory, job) in bindings {
            let state = &self.jobs[&job];
            if state.state() == S::Completed {
                self.capture_production_activation(world, tick, job)?;
                continue;
            }
            if terminal(state.state()) {
                continue;
            }
            let entity = EntityId::from_raw(factory.0);
            let Some(native_factory) = world.entities.get(entity) else {
                // A missing producer does not prove that its product frame was
                // deleted, nor that any spend can be refunded. Stop its lease
                // before generic EntityDestroyed handling considers builders.
                if state.state() != S::Unresolved {
                    self.record(job, tick, E::Unresolved)?;
                }
                if self.leases.get(&factory) == Some(&job) {
                    self.leases.remove(&factory);
                }
                continue;
            };
            let definition = world
                .catalog
                .get(native_factory.definition)
                .ok_or_else(|| err("factory definition unavailable"))?;
            if native_factory.owner != self.side || !definition.strategic.is_factory {
                return Err(err("production source is not this side's factory"));
            }
            // A lost queue acknowledgment must not be replaced with a guess
            // about whichever item is currently being manufactured.
            if state.state() == S::Dispatched
                || (state.state() == S::Unresolved && state.project().is_none())
            {
                continue;
            }
            // Native factory release makes the product active directly and
            // currently emits no EntityActivated event. Completion is proven
            // by the tracked release; activation separately by the exact owned
            // product's current state. A same-tick loss may leave no live entity.
            if let Some(released) = world.events.iter().find(|event| {
                matches!(event, WorldEvent::FactoryReleased { factory: source, .. } if *source == entity)
            }) {
                self.ingest_factory_release(tick, released)?;
                self.capture_production_activation(world, tick, job)?;
                continue;
            }
            let native_state = world
                .factory_state(entity)
                .ok_or_else(|| err("owned production source has no factory state"))?;
            let (item, project) = match native_state {
                FactoryState::Idle => continue,
                FactoryState::Starting { item } => (item, None),
                FactoryState::Constructing { item, project_id }
                | FactoryState::Releasing { item, project_id }
                | FactoryState::ExitBlocked { item, project_id } => (item, Some(*project_id)),
            };
            if item.definition != state.definition() {
                return Err(err("native factory item does not match production job"));
            }
            let Some(project) = project else {
                continue;
            };
            if let Some(old) = state.project() {
                if old.0 != project {
                    return Err(err("factory changed project within a production job"));
                }
            }
            if self
                .projects
                .get(&project)
                .is_some_and(|other| *other != job)
            {
                return Err(err("factory project is already bound to another job"));
            }
            if let Some(frame) = world.project_entity(project) {
                let product = world
                    .entities
                    .get(frame)
                    .ok_or_else(|| err("factory product entity unavailable"))?;
                let product_def = world
                    .catalog
                    .get(product.definition)
                    .ok_or_else(|| err("factory product definition unavailable"))?;
                if product.owner != self.side || product_def.name != state.definition() {
                    return Err(err("factory product does not match owned production job"));
                }
            }
            if state.project().is_none() {
                self.record(
                    job,
                    tick,
                    E::Ordered {
                        project: ConstructionId(project),
                    },
                )?;
            }
            self.projects.insert(project, job);
        }
        Ok(())
    }

    fn capture_production_activation(
        &mut self,
        world: &World,
        tick: Tick,
        job: JobId,
    ) -> Result<(), AdapterError> {
        let state = &self.jobs[&job];
        if state.state() != S::Completed || state.activated() {
            return Ok(());
        }
        let frame = state
            .frame()
            .ok_or_else(|| err("completed production has no product frame"))?;
        let Some(product) = world.entities.get(EntityId::from_raw(frame.0)) else {
            return Ok(());
        };
        let definition = world
            .catalog
            .get(product.definition)
            .ok_or_else(|| err("released product definition unavailable"))?;
        if active_product(
            self.side,
            state.definition(),
            product.owner,
            &definition.name,
            product.is_active(),
        )? {
            self.record(job, tick, E::Activated { frame })?;
        }
        Ok(())
    }

    /// Factory release, rather than a factory's coordinates or queue acceptance,
    /// completes the exact tracked product. Activation remains a separate event.
    pub(super) fn ingest_factory_release(
        &mut self,
        tick: Tick,
        event: &WorldEvent,
    ) -> Result<(), AdapterError> {
        let WorldEvent::FactoryReleased { factory, entity } = event else {
            return Ok(());
        };
        let factory = UnitId(factory.to_raw());
        let frame = UnitId(entity.to_raw());
        let Some(&job) = self.factory_jobs.get(&factory) else {
            return Ok(());
        };
        // Retained frame identities keep a delayed duplicate of an old product
        // from completing a newly registered item on the same factory.
        if let Some(&previous) = self.frames.get(&frame) {
            let old = &self.jobs[&previous];
            if old.builder() != factory {
                return Err(err("released frame belongs to a different producer"));
            }
            if old.completed_tick().is_some() {
                return Ok(());
            }
            if previous != job {
                return Err(err("released frame belongs to a different production job"));
            }
        }
        let state = &self.jobs[&job];
        if state.frame() != Some(frame) {
            return Err(err("factory release does not match tracked product frame"));
        }
        let project = state
            .project()
            .ok_or_else(|| err("factory release has no acknowledged project"))?;
        if self
            .projects
            .get(&project.0)
            .is_some_and(|other| *other != job)
        {
            return Err(err(
                "released project belongs to a different production job",
            ));
        }
        if terminal(state.state()) {
            return if state.completed_tick().is_some() {
                Ok(())
            } else {
                Err(err("factory released a terminal production job"))
            };
        }
        if state.progress() != 1.0 {
            return Err(err("factory release lacks final native progress and spend"));
        }
        self.record(job, tick, E::Completed { project, frame })?;
        self.projects.insert(project.0, job);
        self.frames.insert(frame, job);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::active_product;

    #[test]
    fn production_activation_requires_owned_matching_active_product() {
        assert!(active_product(0, "armck", 0, "armck", true).unwrap());
        assert!(!active_product(0, "armck", 0, "armck", false).unwrap());
        assert!(active_product(0, "armck", 1, "armck", true).is_err());
        assert!(active_product(0, "armck", 0, "armpw", true).is_err());
    }
}
