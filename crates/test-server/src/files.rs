//! The files of the SSH server: a folder of this computer, which the client sees as `/home/demo`.

use std::{
    collections::HashMap,
    fs::{File, Metadata, OpenOptions},
    io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _},
    path::PathBuf,
};

use russh_sftp::{
    protocol::{
        Attrs, Data, File as Named, FileAttributes, Handle, Name, OpenFlags, SftpHandle, SftpString, Status, StatusCode,
    },
    server::Handler,
};

const HOME: &str = "/home/demo";

enum Open {
    File(File),
    /// What is left to tell.
    Folder(Vec<Named>),
}

pub(crate) struct Disk {
    home: PathBuf,
    open: HashMap<Vec<u8>, Open>,
    last: u64,
}

fn failed(error: &std::io::Error) -> StatusCode {
    match error.kind() {
        ErrorKind::NotFound => StatusCode::NoSuchFile,
        ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

fn attributes(about: &Metadata) -> FileAttributes {
    let mut attributes = FileAttributes {
        size: Some(about.len()),
        permissions: Some(0o644),
        ..FileAttributes::empty()
    };
    attributes.set_dir(about.is_dir());
    if about.is_file() {
        attributes.set_regular(true);
    }
    attributes
}

fn done(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

impl Disk {
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            open: HashMap::new(),
            last: 0,
        }
    }

    /// Nothing outside of the home folder exists. Those with `denied` in their name belong to somebody else.
    fn place(&self, path: &SftpString) -> Result<PathBuf, StatusCode> {
        let path = path.to_str().map_err(|_| StatusCode::NoSuchFile)?;
        let inside = path.strip_prefix(HOME).ok_or(StatusCode::NoSuchFile)?;
        if inside.split('/').any(|part| part == "..") || inside.contains('\\') {
            return Err(StatusCode::NoSuchFile);
        }
        if inside.contains("denied") {
            return Err(StatusCode::PermissionDenied);
        }
        Ok(self.home.join(inside.trim_start_matches('/')))
    }

    fn keep(&mut self, id: u32, open: Open) -> Handle {
        self.last += 1;
        let handle = self.last.to_string().into_bytes();
        self.open.insert(handle.clone(), open);
        Handle {
            id,
            handle: handle.into(),
        }
    }

    fn file(&mut self, handle: &SftpHandle) -> Result<&mut File, StatusCode> {
        match self.open.get_mut(handle.as_bytes()) {
            Some(Open::File(file)) => Ok(file),
            _ => Err(StatusCode::Failure),
        }
    }
}

impl Handler for Disk {
    type Error = StatusCode;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported
    }

    async fn open(
        &mut self,
        id: u32,
        path: SftpString,
        flags: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        let place = self.place(&path)?;
        let file = OpenOptions::from(flags).open(place).map_err(|error| failed(&error))?;
        Ok(self.keep(id, Open::File(file)))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, Self::Error> {
        self.open.remove(handle.as_bytes());
        Ok(done(id))
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, offset: u64, len: u32) -> Result<Data, Self::Error> {
        let file = self.file(&handle)?;
        let mut data = Vec::new();
        let read = file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| file.take(len.min(65_536).into()).read_to_end(&mut data));
        match read {
            Ok(0) => Err(StatusCode::Eof),
            Ok(_) => Ok(Data { id, data }),
            Err(error) => Err(failed(&error)),
        }
    }

    async fn write(&mut self, id: u32, handle: SftpHandle, offset: u64, data: Vec<u8>) -> Result<Status, Self::Error> {
        let file = self.file(&handle)?;
        let written = file.seek(SeekFrom::Start(offset)).and_then(|_| file.write_all(&data));
        written.map(|()| done(id)).map_err(|error| failed(&error))
    }

    async fn lstat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Self::Error> {
        let about = std::fs::symlink_metadata(self.place(&path)?).map_err(|error| failed(&error))?;
        let attrs = attributes(&about);
        Ok(Attrs { id, attrs })
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Self::Error> {
        self.lstat(id, path).await
    }

    async fn setstat(&mut self, id: u32, _: SftpString, _: FileAttributes) -> Result<Status, Self::Error> {
        Ok(done(id))
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Result<Handle, Self::Error> {
        let inside = std::fs::read_dir(self.place(&path)?).map_err(|error| failed(&error))?;
        let named = inside.filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().to_str()?.to_owned();
            Some(Named::new(name, attributes(&entry.metadata().ok()?)))
        });
        let named = named.collect();
        Ok(self.keep(id, Open::Folder(named)))
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, Self::Error> {
        match self.open.get_mut(handle.as_bytes()) {
            Some(Open::Folder(files)) if !files.is_empty() => Ok(Name {
                id,
                files: std::mem::take(files),
            }),
            Some(Open::Folder(_)) => Err(StatusCode::Eof),
            _ => Err(StatusCode::Failure),
        }
    }

    async fn remove(&mut self, id: u32, path: SftpString) -> Result<Status, Self::Error> {
        let removed = std::fs::remove_file(self.place(&path)?);
        removed.map(|()| done(id)).map_err(|error| failed(&error))
    }

    async fn mkdir(&mut self, id: u32, path: SftpString, _: FileAttributes) -> Result<Status, Self::Error> {
        let made = std::fs::create_dir(self.place(&path)?);
        made.map(|()| done(id)).map_err(|error| failed(&error))
    }

    async fn realpath(&mut self, id: u32, path: SftpString) -> Result<Name, Self::Error> {
        let path = if path == "." { HOME.into() } else { path };
        let files = vec![Named::dummy(path)];
        Ok(Name { id, files })
    }

    /// As version 3 says: not over a file that is there.
    async fn rename(&mut self, id: u32, from: SftpString, to: SftpString) -> Result<Status, Self::Error> {
        let (from, to) = (self.place(&from)?, self.place(&to)?);
        if to.exists() {
            return Err(StatusCode::Failure);
        }
        std::fs::rename(from, to)
            .map(|()| done(id))
            .map_err(|error| failed(&error))
    }
}
