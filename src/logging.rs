use std::sync::Once;

use tracing_subscriber::{fmt, EnvFilter};

static INIT: Once = Once::new();

pub fn init_logging() {
    INIT.call_once(|| {
        let filter =
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("geodb=info"));

        fmt()
            .with_env_filter(filter)
            .with_target(false)
            .compact()
            .init();
    });
}
