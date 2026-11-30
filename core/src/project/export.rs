//! Encoding the package (checklist 7.06): every delivery file of the asset list, made from its section's current
//! master, as an MP3 with the same settings, one after another, with progress and cancellation. Staging, promotion to
//! the delivery folder and the manifest are 7.08's.

use super::assets::{AssetList, Ready};
use super::model::Manifest;
use super::store::Project;
use crate::encode::{self, Encoded, Lame, Mp3Settings};
use std::path::{Path, PathBuf};

/// One file to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub section: String,
    /// The delivery file's name, with `.mp3`.
    pub file_name: String,
    /// The master it is cut from, relative to the project folder, and the stretch of it.
    pub master: String,
    pub from: u64,
    pub to: u64,
}

/// The files to make, in listening order with the sample last. Refused, with every reason, when a section's master
/// is not current: an MP3 is only ever made from the master that matches the edit.
pub fn jobs(p: &Project, list: &AssetList) -> Result<Vec<Job>, String> {
    jobs_from(&p.manifest, list)
}

/// As `jobs`, from a project's manifest alone (for a delivery running on its own thread).
pub fn jobs_from(m: &Manifest, list: &AssetList) -> Result<Vec<Job>, String> {
    let mut out = Vec::new();
    let mut not_ready = Vec::new();
    for a in list.listening.iter().chain(&list.samples) {
        let Ready::Current(id) = &a.ready else {
            not_ready.push(a.spoken_heading.clone());
            continue;
        };
        let master = m.masters.iter().find(|x| &x.id == id).ok_or("a master is missing from the project")?;
        for part in &a.parts {
            out.push(Job { section: a.section.clone(), file_name: format!("{}.mp3", part.file_name), master: master.file.clone(), from: part.from, to: part.to });
        }
    }
    if !not_ready.is_empty() {
        return Err(format!("these are not mastered as they are now, so they cannot be encoded: {}", not_ready.join(", ")));
    }
    Ok(out)
}

/// Encodes the jobs into `folder` (which must exist; a file already there is never written over). `progress` is told
/// the job's index, and the frames done and in all, and returns false to cancel: the file being made is removed and
/// the ones finished are kept. Returns each file as read back from its frames.
pub fn encode_all(p: &Project, jobs: &[Job], lame: &Lame, settings: &Mp3Settings, folder: &Path, mut progress: impl FnMut(usize, u64, u64) -> bool) -> Result<Vec<Encoded>, String> {
    let total: u64 = jobs.iter().map(|j| j.to - j.from).sum();
    let mut before = 0u64;
    let mut out = Vec::new();
    for (i, j) in jobs.iter().enumerate() {
        let target: PathBuf = folder.join(&j.file_name);
        let done = encode::encode_wav(lame, settings, &p.root().join(&j.master), j.from, j.to, &target, |d, _| progress(i, before + d, total))?;
        before += j.to - j.from;
        out.push(done);
    }
    Ok(out)
}
