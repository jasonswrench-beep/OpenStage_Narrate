//! OpenStage Narrate's engine. Everything that reads, writes or measures audio lives here, so the checker, the
//! recorder and the export use one implementation, and all of it can be tested without a window.

pub mod fixtures;
pub mod measure;
pub mod mp3;
pub mod wav;

#[cfg(test)]
mod testdir;

/// The engine's version (the workspace version).
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
