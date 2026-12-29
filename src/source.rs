//! A delivery: one document, a folder, or a zip archive.

use std::{
    fs::{self, File},
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
};

use zip::ZipArchive;

use crate::{Error, limits};

/// One document of a delivery.
pub(crate) struct Document {
    /// Its name inside the delivery.
    pub(crate) name: String,
    /// Its size as stated, to read large ones first. Nothing relies on it.
    pub(crate) size: u64,
    at: At,
}

enum At {
    Path(PathBuf),
    Member(usize),
}

pub(crate) struct Source {
    path: PathBuf,
    archive: bool,
    /// By name.
    pub(crate) documents: Vec<Document>,
    /// Names of what is no document, by name.
    pub(crate) left_out: Vec<String>,
}

impl Source {
    pub(crate) fn open(path: &Path) -> Result<Self, Error> {
        let failed = |error| Error::Open { path: path.to_owned(), error };
        let mut source =
            Self { path: path.to_owned(), archive: false, documents: Vec::new(), left_out: Vec::new() };
        if fs::metadata(path).map_err(failed)?.is_dir() {
            source.walk().map_err(failed)?;
            if source.files() > limits::FILES {
                return Err(Error::Limit { what: "files", limit: limits::FILES });
            }
        } else {
            let mut file = File::open(path).map_err(failed)?;
            let mut magic = Vec::new();
            (&mut file).take(4).read_to_end(&mut magic).map_err(failed)?;
            let named = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
            if named || matches!(magic.as_slice(), b"PK\x03\x04" | b"PK\x05\x06") {
                source.archive = true;
                source.list()?;
            } else {
                let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
                let size = file.metadata().map_err(failed)?.len();
                source.documents.push(Document { name, size, at: At::Path(path.to_owned()) });
            }
        }
        if source.documents.is_empty() {
            return Err(Error::Empty { path: path.to_owned() });
        }
        source.documents.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        source.left_out.sort_unstable();
        Ok(source)
    }

    /// The files of a folder and of the folders in it. Links are not followed: they may lead out of the delivery, or
    /// in circles. Ends early beyond the limit.
    fn walk(&mut self) -> io::Result<()> {
        let mut folders = vec![(self.path.clone(), String::new())];
        while let Some((folder, prefix)) = folders.pop() {
            for entry in fs::read_dir(folder)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
                if kind.is_dir() {
                    folders.push((entry.path(), name + "/"));
                } else if kind.is_file() && is_document(&name) {
                    self.documents.push(Document {
                        name,
                        size: entry.metadata()?.len(),
                        at: At::Path(entry.path()),
                    });
                } else {
                    self.left_out.push(name);
                }
                if self.files() > limits::FILES {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    fn files(&self) -> usize {
        self.documents.len() + self.left_out.len()
    }

    fn list(&mut self) -> Result<(), Error> {
        let mut archive = self.archive()?;
        if archive.has_duplicate_names() {
            return Err(self.damaged("two members have the same name, so that nobody can say which is meant"));
        }
        if archive.len() > limits::FILES {
            return Err(Error::Limit { what: "files", limit: limits::FILES });
        }
        for index in 0..archive.len() {
            let member = archive.by_index_raw(index).map_err(|error| self.damaged(error))?;
            let name = match member.name() {
                Ok(name) => name.into_owned(),
                Err(_) => String::from_utf8_lossy(member.name_raw()).into_owned(),
            };
            if member.is_dir() {
                continue;
            }
            if member.is_file() && is_document(&name) {
                self.documents.push(Document { name, size: member.size(), at: At::Member(index) });
            } else {
                self.left_out.push(name);
            }
        }
        Ok(())
    }

    fn archive(&self) -> Result<ZipArchive<BufReader<File>>, Error> {
        let file = File::open(&self.path).map_err(|error| Error::Open { path: self.path.clone(), error })?;
        ZipArchive::new(BufReader::new(file)).map_err(|error| self.damaged(error))
    }

    fn damaged(&self, reason: impl ToString) -> Error {
        Error::Archive { path: self.path.clone(), reason: reason.to_string() }
    }

    /// Access of one thread to the documents.
    pub(crate) fn reader(&self) -> Result<DocumentReader, Error> {
        Ok(DocumentReader { archive: if self.archive { Some(self.archive()?) } else { None } })
    }
}

pub(crate) struct DocumentReader {
    archive: Option<ZipArchive<BufReader<File>>>,
}

impl DocumentReader {
    pub(crate) fn open(&mut self, document: &Document) -> io::Result<Box<dyn Read + '_>> {
        match (&document.at, &mut self.archive) {
            (At::Path(path), _) => Ok(Box::new(File::open(path)?)),
            (At::Member(index), Some(archive)) => {
                Ok(Box::new(archive.by_index(*index).map_err(io::Error::other)?))
            }
            (At::Member(_), None) => Err(io::ErrorKind::NotFound.into()),
        }
    }
}

/// XML by its name, and none of the companions that macOS adds to archives and folders.
fn is_document(name: &str) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    let extension = file.rsplit_once('.').map(|(_, extension)| extension);
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
        && !file.starts_with("._")
        && !name.starts_with("__MACOSX/")
}
