//! OpenStage Narrate's engine. Everything that reads, writes or measures audio lives here, so the checker, the
//! recorder and the export use one implementation, and all of it can be tested without a window.

pub mod analysis;
pub mod breaths;
pub mod check;
pub mod clip;
pub mod declick;
pub mod deplosive;
pub mod denoise;
pub mod cover;
pub mod encode;
pub mod fixtures;
pub mod eq;
pub mod hum;
pub mod intake;
pub mod mastering;
pub mod measure;
pub mod mp3;
pub mod par;
pub mod pdf;
pub mod profile;
pub mod project;
pub mod peaks;
pub mod record;
pub mod render;
pub mod repair;
pub mod report;
pub mod resample;
pub mod roomtone;
pub mod sessions;
pub mod space;
pub mod spectro;
pub mod spacing;
pub mod tonematch;
pub mod stretch;
pub mod suggest;
pub mod targets;
pub mod wav;

#[cfg(test)]
mod testdir;

/// The engine's version (the workspace version).
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
