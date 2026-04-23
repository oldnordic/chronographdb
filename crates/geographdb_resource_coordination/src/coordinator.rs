use crate::{DroneId, ResourceId};

pub struct ResourceCoordinator {
    pub id: DroneId,
}

pub struct ResourceAllocation {
    pub drone_id: DroneId,
    pub resources: Vec<ResourceId>,
}

impl ResourceCoordinator {
    pub fn new(id: DroneId) -> Self {
        ResourceCoordinator {
            id,
        }
    }
}
