//! Book projects (checklist phase 03): the project folder and its manifest, safe saving, manuscript import, the
//! outline, performance notes and manuscript revisions; takes (phase 04) and their edits (phase 05). Everything here can be used and tested without a window.

pub mod assets;
pub mod delivery;
pub mod export;
pub mod import;
pub mod masters;
pub mod model;
pub mod ops;
pub mod packet;
pub mod proof;
pub mod revision;
pub mod store;
pub mod takes;
pub mod timeline;

pub use model::*;
pub use ops::Op;
pub use store::{OpenReport, Project};
