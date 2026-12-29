//! Finding the session transcripts under the history root.

#![expect(
    clippy::disallowed_methods,
    reason = "listing the transcript files is the start of the pipeline"
)]

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, DirEntry, File};
use std::io::{self, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use jiff::tz::TimeZone;

use crate::failure::Failure;
use crate::transcript::archive::{self, Entry};
use crate::transcript::meta::{self, Spawn};

/// The size of the largest `.meta.json` read. The ones observed hold a few
/// short values; a larger file is not one.
pub const MAX_META_BYTES: u64 = 0x0010_0000;

/// The directory the Finder and ditto put a file's resource fork and
/// extended attributes in, in a zip they write.
const RESOURCE_FORKS: &str = "__MACOSX/";

/// The transcripts under a root, and what could not be listed.
#[derive(Debug, Default)]
pub struct Found {
    /// The transcripts, sorted by the bytes of their paths.
    pub sessions: Vec<SessionFile>,
    /// Directories and files that were skipped.
    pub warnings: Vec<Warning>,
}

/// One transcript found under the history root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionFile {
    /// The index of its entry in the zip archive it is read from; `None`
    /// for a file on disk.
    pub entry: Option<usize>,
    /// When the file was last written to.
    pub modified: SystemTime,
    /// Whether `modified` tells when the file was last written well
    /// enough to skip it for a range that starts later: not for an entry
    /// of a zip with only a DOS time, a local time in a zone the zip does
    /// not name, which some writers set to 1980-01-01.
    pub modified_exact: bool,
    /// The transcript of the session a sub-agent's transcript belongs to,
    /// `<project>/<session>.jsonl`; `None` for the session itself.
    pub parent: Option<PathBuf>,
    /// The transcript file.
    pub path: PathBuf,
    /// The project directory's name, such as `-Users-alice-blog`; Claude
    /// Code encodes the cwd this way.
    pub project: String,
    /// The file name without `.jsonl`, such as `agent-1a2b`, for a
    /// sub-agent's transcript; `None` for the session itself.
    pub subagent: Option<String>,
}

/// A directory or file that was skipped, and why.
#[derive(Debug)]
pub struct Warning {
    /// What went wrong.
    pub error: io::Error,
    /// The directory or file.
    pub path: PathBuf,
}

impl Found {
    /// Adds `entry` when it is a regular `.jsonl` file, as a sub-agent's
    /// transcript of the session in `parent` when that is set.
    fn add(&mut self, entry: &DirEntry, project: &str, parent: Option<&Path>) {
        if !is(entry, fs::FileType::is_file) {
            return;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = file_name.strip_suffix(".jsonl") else {
            return;
        };
        let path = entry.path();
        let modified = match entry.metadata().and_then(|metadata| metadata.modified()) {
            Ok(time) => time,
            Err(error) => {
                self.warn(&path, error);
                return;
            }
        };
        self.sessions.push(SessionFile {
            modified,
            parent: parent.map(Path::to_path_buf),
            modified_exact: true,
            path,
            project: project.to_owned(),
            entry: None,
            subagent: parent.map(|_| stem.to_owned()),
        });
    }

    /// Adds the sub-agent transcripts in `dir`, which most sessions do not
    /// have, as those of the session in `parent`. A `dir` that is a symlink
    /// is skipped.
    fn add_subagents(&mut self, dir: &Path, project: &str, parent: &Path) {
        // read_dir follows a symlink, which could lead outside the root.
        match fs::symlink_metadata(dir) {
            Ok(metadata) if metadata.file_type().is_dir() => {}
            Ok(_) => return,
            Err(error) if error.kind() == ErrorKind::NotFound => return,
            Err(error) => {
                self.warn(dir, error);
                return;
            }
        }
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return,
            Err(error) => {
                self.warn(dir, error);
                return;
            }
        };
        for item in entries {
            match item {
                Ok(entry) => self.add(&entry, project, Some(parent)),
                Err(error) => self.warn(dir, error),
            }
        }
    }

    /// The entries of `dir`, or `None` with a warning when it cannot be
    /// listed.
    fn list(&mut self, dir: &Path) -> Option<Vec<DirEntry>> {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => {
                self.warn(dir, error);
                return None;
            }
        };
        let mut listed = Vec::new();
        for item in entries {
            match item {
                Ok(entry) => listed.push(entry),
                Err(error) => self.warn(dir, error),
            }
        }
        Some(listed)
    }

    /// Records that `path` was skipped.
    fn warn(&mut self, path: &Path, error: io::Error) {
        self.warnings.push(Warning {
            error,
            path: path.to_owned(),
        });
    }
}

/// Where the transcripts are read from: the history root, or a zip of it.
pub enum Root {
    /// A directory.
    Dir(PathBuf),
    /// A zip archive.
    Zip(Box<Zip>),
}

impl Root {
    /// What a `Root` reads `file`, a transcript it found, from: `None`
    /// for a file on disk, which the caller opens.
    ///
    /// # Errors
    ///
    /// When its entry cannot be read, as when it is encrypted.
    pub fn contents(&mut self, file: &SessionFile) -> Option<io::Result<Box<dyn Read + '_>>> {
        let Self::Zip(ref mut zip) = *self else {
            return None;
        };
        let index = file.entry?;
        Some(zip.read(index))
    }

    /// Lists the transcripts, as `find_sessions` does under a directory.
    ///
    /// # Errors
    ///
    /// When a directory root cannot be listed.
    pub fn find_sessions(&self, subagents: bool) -> io::Result<Found> {
        match *self {
            Self::Dir(ref root) => find_sessions(root, subagents),
            Self::Zip(ref zip) => Ok(zip.find_sessions(subagents)),
        }
    }

    /// Opens the history root at `root`: a directory, or a zip of it,
    /// whose DOS times are read in `zone`. `<zip>#<dir>` names the
    /// directory in the zip to read, when no file is at the whole path;
    /// without it, a zip whose only top-level directory is `projects/`
    /// is read from there.
    ///
    /// # Errors
    ///
    /// When `root` names nothing, or neither a directory nor a regular
    /// file, or a file that is not a zip archive ccdig can list, or
    /// `<zip>#<dir>` names a directory the zip does not have.
    pub fn open(root: &Path, zone: &TimeZone) -> Result<Self, Failure> {
        let not_found = match fs::metadata(root) {
            Ok(metadata) if metadata.is_dir() => return Ok(Self::Dir(root.to_path_buf())),
            Ok(metadata) if metadata.is_file() => return Zip::open(root, None, zone),
            Ok(_) => {
                return Err(Failure::ListProjects(io::Error::new(
                    ErrorKind::InvalidInput,
                    "not a directory or a zip archive",
                )));
            }
            Err(error) => error,
        };
        let bytes = root.as_os_str().as_encoded_bytes();
        let split = bytes
            .iter()
            .rposition(|&byte| byte == b'#')
            .and_then(|at| Some((bytes.get(..at)?, bytes.get(at.saturating_add(1)..)?)));
        if let Some((archive_bytes, inside)) = split {
            // Split at an ASCII byte, so both halves are what the OS gave.
            let archive_path = PathBuf::from(OsString::from(
                String::from_utf8_lossy(archive_bytes).into_owned(),
            ));
            let exact = archive_path.as_os_str().as_encoded_bytes() == archive_bytes;
            if exact && fs::metadata(&archive_path).is_ok_and(|metadata| metadata.is_file()) {
                let start = String::from_utf8_lossy(inside).into_owned();
                return Zip::open(&archive_path, Some(&start), zone);
            }
        }
        Err(Failure::ListProjects(not_found))
    }

    /// How the sub-agent whose transcript is `file` was started, as
    /// `read_spawn` reads it from a directory.
    ///
    /// # Errors
    ///
    /// As `read_spawn`.
    pub fn read_spawn(&mut self, file: &SessionFile) -> Result<Spawn, Warning> {
        match *self {
            Self::Dir(_) => read_spawn(&file.path),
            Self::Zip(ref mut zip) => zip.read_spawn(file),
        }
    }
}

/// A zip archive of the history root, open for reading.
pub struct Zip {
    /// The archive.
    archive: BufReader<File>,
    /// The files it lists that are safe to read.
    entries: Vec<Entry>,
    /// The index of each of those files, by name.
    names: HashMap<String, usize>,
    /// The archive's path.
    path: PathBuf,
    /// The directory in the archive the history root is, as a prefix of
    /// the names: empty, or ending in `/`.
    start: String,
}

impl Zip {
    /// Lists the transcripts under `start`, as `find_sessions` lists them
    /// under a directory, with a warning for each file under it that must
    /// not be read, as a symlink.
    fn find_sessions(&self, subagents: bool) -> Found {
        let mut found = Found::default();
        for (index, entry) in self.entries.iter().enumerate() {
            let Some(relative) = entry.name().strip_prefix(&self.start) else {
                continue;
            };
            if let Some(problem) = entry.problem() {
                if !relative.is_empty() && !relative.ends_with('/') {
                    found.warn(
                        &self.virtual_path(entry.name()),
                        io::Error::new(ErrorKind::InvalidData, problem),
                    );
                }
                continue;
            }
            let parts: Vec<&str> = relative.split('/').collect();
            let (project, session, agent) = match parts[..] {
                [project, file] => (project, file, None),
                [project, session, "subagents", file] if subagents => {
                    (project, session, Some(file))
                }
                _ => continue,
            };
            let Some(stem) = agent.unwrap_or(session).strip_suffix(".jsonl") else {
                continue;
            };
            if project.is_empty() {
                continue;
            }
            let parent = agent
                .map(|_| self.virtual_path(&format!("{}{project}/{session}.jsonl", self.start)));
            found.sessions.push(SessionFile {
                modified: entry.modified(),
                modified_exact: entry.exact_time(),
                parent,
                path: self.virtual_path(entry.name()),
                project: project.to_owned(),
                entry: Some(index),
                subagent: agent.map(|_| stem.to_owned()),
            });
        }
        found
            .sessions
            .sort_by(|left, right| bytes(&left.path).cmp(bytes(&right.path)));
        found
            .warnings
            .sort_by(|left, right| bytes(&left.path).cmp(bytes(&right.path)));
        found
    }

    /// Opens the zip archive at `path`, reading the history root from the
    /// directory `start` in it, or, when it is `None`, from `projects/`
    /// when that is the only thing at its top.
    fn open(path: &Path, start: Option<&str>, zone: &TimeZone) -> Result<Root, Failure> {
        let failure = |source| Failure::ReadArchive {
            path: path.display().to_string(),
            source,
        };
        let mut archive = BufReader::new(File::open(path).map_err(failure)?);
        let entries = latest(archive::entries(&mut archive, zone).map_err(failure)?);
        let prefix = start.map_or_else(
            || {
                let under_projects = !entries.is_empty()
                    && entries
                        .iter()
                        .all(|entry| entry.name().starts_with("projects/"));
                if under_projects {
                    "projects/".to_owned()
                } else {
                    String::new()
                }
            },
            |named| {
                let trimmed = named.trim_matches('/');
                if trimmed.is_empty() {
                    String::new()
                } else {
                    format!("{trimmed}/")
                }
            },
        );
        // A directory named that the zip does not have is a mistake, as a
        // missing directory root is.
        if !prefix.is_empty()
            && !entries
                .iter()
                .any(|entry| entry.name().starts_with(&prefix))
        {
            return Err(failure(io::Error::new(
                ErrorKind::NotFound,
                format!("no directory {prefix} in it"),
            )));
        }
        // A `.meta.json` that must not be read is warned about with the
        // transcripts, and read as missing.
        let names = entries
            .iter()
            .enumerate()
            .filter(|&(_, entry)| entry.problem().is_none())
            .map(|(index, entry)| (entry.name().to_owned(), index))
            .collect();
        Ok(Root::Zip(Box::new(Self {
            archive,
            entries,
            names,
            path: path.to_path_buf(),
            start: prefix,
        })))
    }

    /// What the entry at `index` holds.
    fn read(&mut self, index: usize) -> io::Result<Box<dyn Read + '_>> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "no such entry"))?;
        archive::open(&mut self.archive, entry)
    }

    /// How the sub-agent whose transcript is `file` was started, from the
    /// entry of the same name with `.meta.json` next to it, as
    /// `read_spawn` reads it from a directory.
    fn read_spawn(&mut self, file: &SessionFile) -> Result<Spawn, Warning> {
        let name = file
            .entry
            .and_then(|index| self.entries.get(index))
            .and_then(|entry| entry.name().strip_suffix(".jsonl"))
            .map(|stem| format!("{stem}.meta.json"));
        let Some((index, meta_name)) =
            name.and_then(|meta_name| Some((*self.names.get(&meta_name)?, meta_name)))
        else {
            return Ok(Spawn::default());
        };
        let path = self.virtual_path(&meta_name);
        let warning = |error| Warning {
            error,
            path: path.clone(),
        };
        let mut meta_bytes = Vec::new();
        self.read(index)
            .and_then(|contents| {
                contents
                    .take(MAX_META_BYTES.saturating_add(1))
                    .read_to_end(&mut meta_bytes)
            })
            .map_err(warning)?;
        decode_spawn(&meta_bytes).map_err(warning)
    }

    /// The path a file named `name` in the archive is shown at:
    /// `<archive>#<name>`.
    fn virtual_path(&self, name: &str) -> PathBuf {
        let mut path = self.path.clone().into_os_string();
        path.push("#");
        path.push(name);
        PathBuf::from(path)
    }
}

/// The entries of `listed` that hold the history: the last of each name,
/// as an update that appends a newer copy of a file leaves the older one
/// in the zip, without the resource forks the Finder and ditto add.
fn latest(listed: Vec<Entry>) -> Vec<Entry> {
    let mut seen = HashSet::new();
    let mut kept: Vec<Entry> = listed
        .into_iter()
        .rev()
        .filter(|entry| {
            !entry.name().starts_with(RESOURCE_FORKS) && seen.insert(entry.name().to_owned())
        })
        .collect();
    kept.reverse();
    kept
}

/// The bytes of `path`, which compare the way Go compares path strings.
pub fn bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

/// Lists the transcripts under `root`.
///
/// Claude Code stores a session as `root/<project>/<session>.jsonl` and its
/// sub-agents as `root/<project>/<session>/subagents/<agent>.jsonl`. Other
/// deeper files, such as `tool-results/`, are not transcripts. The
/// sub-agents are listed only when `subagents` is set. Only regular files
/// are listed: a symlink could point outside `root`, and a FIFO would
/// block.
///
/// # Errors
///
/// When `root` cannot be listed. A project directory that cannot be listed,
/// or a file that vanishes while listing (a live session being cleaned
/// up), is a warning instead.
pub fn find_sessions(root: &Path, subagents: bool) -> io::Result<Found> {
    let mut found = Found::default();
    for item in fs::read_dir(root)? {
        let project = match item {
            Ok(project) => project,
            Err(error) => {
                found.warn(root, error);
                continue;
            }
        };
        if !is(&project, fs::FileType::is_dir) {
            continue;
        }
        let name = project.file_name().to_string_lossy().into_owned();
        let dir = project.path();
        let Some(entries) = found.list(&dir) else {
            continue;
        };
        for entry in entries {
            if subagents && is(&entry, fs::FileType::is_dir) {
                let session = entry.path();
                let mut parent = session.clone().into_os_string();
                parent.push(".jsonl");
                found.add_subagents(&session.join("subagents"), &name, Path::new(&parent));
            } else {
                found.add(&entry, &name, None);
            }
        }
    }
    // By the whole path, not per directory: "a-b/x" sorts before "a/x".
    found
        .sessions
        .sort_by(|left, right| bytes(&left.path).cmp(bytes(&right.path)));
    Ok(found)
}

/// Whether `entry`, not following symlinks, has the type `test` checks.
fn is(entry: &DirEntry, test: fn(&fs::FileType) -> bool) -> bool {
    entry.file_type().is_ok_and(|kind| test(&kind))
}

/// Whether `path` names a directory, following symlinks; `false` when that
/// cannot be told, as when the path is gone.
pub fn is_dir(path: &str) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

/// How the sub-agent whose transcript is at `transcript` was started, from
/// the `.meta.json` of the same name next to it. A missing file, or one
/// that is not a regular file, says nothing.
///
/// # Errors
///
/// When the file cannot be read, is larger than `MAX_META_BYTES`, or is
/// not a JSON object.
pub fn read_spawn(transcript: &Path) -> Result<Spawn, Warning> {
    // `agent-1.jsonl` to `agent-1.meta.json`, keeping a name that is not
    // UTF-8.
    let path = transcript.with_extension("meta.json");
    let warning = |error| Warning {
        error,
        path: path.clone(),
    };
    // Not following a symlink, which could lead outside the root, nor
    // opening a FIFO, which would block.
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Ok(Spawn::default()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Spawn::default()),
        Err(error) => return Err(warning(error)),
    }
    let mut bytes = Vec::new();
    // One byte past the limit tells a file over it.
    File::open(&path)
        .and_then(|file| {
            file.take(MAX_META_BYTES.saturating_add(1))
                .read_to_end(&mut bytes)
        })
        .map_err(warning)?;
    decode_spawn(&bytes).map_err(warning)
}

/// How a sub-agent was started, from `bytes`, its `.meta.json` read up to
/// one byte past `MAX_META_BYTES`.
///
/// # Errors
///
/// When it is larger than `MAX_META_BYTES`, or not a JSON object.
fn decode_spawn(bytes: &[u8]) -> io::Result<Spawn> {
    if u64::try_from(bytes.len()).map_or(true, |len| len > MAX_META_BYTES) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("larger than {} KiB", MAX_META_BYTES >> 10_u32),
        ));
    }
    meta::decode(bytes)
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "not a sub-agent's meta file"))
}

#[cfg(test)]
mod tests;
