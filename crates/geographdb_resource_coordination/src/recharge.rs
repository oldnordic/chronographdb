use crate::DroneId;

pub struct RechargeManager {
    pub stations: Vec<DroneId>,
}

pub struct RechargeStation {
    pub id: DroneId,
    pub location: (f32, f32, f32),
    pub available_pads: usize,
}

impl RechargeManager {
    pub fn new() -> Self {
        RechargeManager {
            stations: Vec::new(),
        }
    }
}
