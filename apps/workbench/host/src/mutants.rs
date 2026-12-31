//! Spike, to throw away: faults to plant with WORKBENCH_MUTANT, to see which test notices.

use std::sync::OnceLock;

pub(crate) fn on(name: &str) -> bool {
    static MUTANT: OnceLock<String> = OnceLock::new();
    cfg!(feature = "testing") && MUTANT.get_or_init(|| std::env::var("WORKBENCH_MUTANT").unwrap_or_default()) == name
}
