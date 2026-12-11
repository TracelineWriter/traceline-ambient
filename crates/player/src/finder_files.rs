use crate::markers::Identity;
use rustix::fs::{self, AtFlags, FileType, Mode, OFlags};
use std::{
    ffi::{OsStr, OsString},
    fs::{File, Metadata},
    io::{self, Read},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};
use traceline_ambient::Piece;

#[derive(Clone, Debug, Eq, PartialEq)]
struct FileStamp {
    device: u64,
    inode: u64,
    bytes: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl From<Metadata> for FileStamp {
    fn from(meta: Metadata) -> Self {
        Self {
            device: meta.dev(),
            inode: meta.ino(),
            bytes: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        }
    }
}

struct Source {
    file: File,
    stamp: FileStamp,
}

impl Source {
    fn open(folder: &File, name: &Path, flags: OFlags) -> io::Result<Self> {
        // A replacement between stat and open must not block on a FIFO or evade fstat.
        let file = File::from(fs::openat(
            folder,
            name,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | flags,
            Mode::empty(),
        )?);
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(not_regular());
        }
        Ok(Self {
            file,
            stamp: metadata.into(),
        })
    }

    fn text(mut self) -> io::Result<String> {
        let mut text = String::new();
        self.file.read_to_string(&mut text)?;
        if FileStamp::from(self.file.metadata()?) != self.stamp {
            return Err(io::Error::other("the file changed while it was being read"));
        }
        Ok(text)
    }
}

fn not_regular() -> io::Error {
    io::Error::other("choose a regular text file")
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Stamp {
    score: FileStamp,
    companion: Option<Result<FileStamp, String>>,
}

pub(crate) struct FinderFiles {
    score_stamp: FileStamp,
    text: String,
    companion: Option<Result<Source, String>>,
}

impl FinderFiles {
    pub(crate) fn read(path: &Path) -> Result<Self, String> {
        let folder = path
            .parent()
            .ok_or("The score needs a containing folder.")?;
        let folder = folder.canonicalize().map_err(|error| error.to_string())?;
        let directory = File::from(
            fs::open(
                &folder,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW_ANY,
                Mode::empty(),
            )
            .map_err(|error| error.to_string())?,
        );
        let name = path.file_name().ok_or("Choose a score file.")?;
        let source = Source::open(&directory, Path::new(name), OFlags::empty())
            .map_err(|error| error.to_string())?;
        let score_stamp = source.stamp.clone();
        let text = source.text().map_err(|error| error.to_string())?;
        let companion =
            Piece::companion_name(&text).map(|name| open_companion(&directory, &folder, name));
        Ok(Self {
            score_stamp,
            text,
            companion,
        })
    }

    pub(crate) fn stamp(&self) -> Stamp {
        Stamp {
            score: self.score_stamp.clone(),
            companion: self.companion.as_ref().map(|source| {
                source
                    .as_ref()
                    .map(|source| source.stamp.clone())
                    .map_err(Clone::clone)
            }),
        }
    }

    pub(crate) fn parse(self) -> Result<(Piece, Identity), String> {
        let companion = self.companion.map(|source| {
            source.and_then(|source| source.text().map_err(|error| error.to_string()))
        });
        let piece = Piece::parse_with_companion(&self.text, |name| match &companion {
            Some(Ok(text)) => Ok(text.clone()),
            Some(Err(error)) => Err(format!("the album « {name} » cannot be read: {error}")),
            None => Err(format!("the companion « {name} » is missing")),
        })
        .map_err(|error| error.to_string())?;
        let sources = std::iter::once(self.text.as_bytes()).chain(
            companion
                .as_ref()
                .and_then(|source| source.as_ref().ok())
                .map(String::as_bytes),
        );
        Ok((piece, Identity::from_sources(sources)))
    }
}

fn open_companion(directory: &File, folder: &Path, name: &str) -> Result<Source, String> {
    let beside = "the companion must be a regular file beside the score";
    if !Path::new(name).file_name().is_some_and(|file| file == name) {
        return Err(beside.into());
    }
    let mut name = OsString::from(name);
    // Inspect each link without letting the filesystem traverse an off-folder target.
    for _ in 0..32 {
        let metadata = fs::statat(directory, &name, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|error| error.to_string())?;
        match FileType::from_raw_mode(metadata.st_mode) {
            FileType::RegularFile => {
                return Source::open(directory, Path::new(&name), OFlags::NOFOLLOW)
                    .map_err(|error| error.to_string());
            }
            FileType::Symlink => {
                let target = fs::readlinkat(directory, &name, Vec::new())
                    .map_err(|error| error.to_string())?;
                let target = Path::new(OsStr::from_bytes(target.to_bytes()));
                let relative = if target.is_absolute() {
                    target.strip_prefix(folder).map_err(|_| beside)?
                } else {
                    target.strip_prefix(".").unwrap_or(target)
                };
                name = relative
                    .file_name()
                    .filter(|file| *file == relative.as_os_str())
                    .ok_or(beside)?
                    .to_os_string();
            }
            _ => return Err(beside.into()),
        }
    }
    Err("the companion link has too many hops: name the adjacent file directly".into())
}
