
mod storage {
    pub mod data_structures {
        pub struct NodeRec { pub id: u64, pub x: f32, pub y: f32, pub z: f32, pub visibility: u8, pub _padding: [u8; 7] }
        pub struct EdgeRec { pub src: u64, pub dst: u64, pub weight: f32 }
    }
    pub mod tiering;  // This will test if tiering module compiles standalone
}

mod concurrency {
    pub mod epoch {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub struct Epoch(pub u64);
        impl Epoch {
            pub fn new(val: u64) -> Self { Epoch(val) }
        }
    }
}

extern crate parking_lot;

pub use storage::tiering;

