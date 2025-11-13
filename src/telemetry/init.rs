//! Tracing Setup for GeoGraphDB
//! 
//! Initializes the structured logging/tracing system for the entire application.

use tracing_subscriber::{EnvFilter, fmt};

pub fn init_tracing() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new("info"));
        
        tracing_subscriber::registry()
            .with(filter)
            .with(fmt::layer())
            .init();
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_tracing_init() {
        // Initialize tracing for tests (this should work without issues)
        super::init_tracing();
        tracing::info!("Tracing initialized for test");
    }
}