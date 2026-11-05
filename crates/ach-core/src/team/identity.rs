use crate::{ControllerId, CoreError, ProposalId};

macro_rules! checked_ids {
    ($name:ident, $id:ident, $first:expr) => {
        /// A checked team-wide identity allocator that never wraps or reuses IDs.
        #[derive(Clone, Debug)]
        pub struct $name {
            next: Option<u64>,
        }

        impl Default for $name {
            fn default() -> Self {
                Self { next: Some($first) }
            }
        }

        impl $name {
            pub fn new(first: u64) -> Result<Self, CoreError> {
                if first == 0 {
                    return Err(CoreError::InvalidInput);
                }
                Ok(Self { next: Some(first) })
            }

            pub fn allocate(&mut self) -> Result<$id, CoreError> {
                let id = self.next.ok_or(CoreError::InvalidInput)?;
                self.next = id.checked_add(1);
                Ok($id(id))
            }
        }
    };
}

checked_ids!(ControllerIds, ControllerId, 1024);
checked_ids!(ProposalIds, ProposalId, 1);

impl ProposalIds {
    /// Scoped bridge to the qualified tactical executor's last-issued counter.
    /// The allocator remains authoritative and is advanced even on rejection.
    pub(crate) fn using_counter<T>(
        &mut self,
        execute: impl FnOnce(&mut u64) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let mut last = self.next.ok_or(CoreError::InvalidInput)? - 1;
        let result = execute(&mut last);
        self.next = last.checked_add(1);
        result
    }
}
