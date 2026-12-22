use std::{fs::Permissions, io, os::unix::fs::PermissionsExt as _, path::Path};

use tempfile::NamedTempFile;

pub fn temp_in(dir: &Path) -> io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .permissions(Permissions::from_mode(0o666))
        .tempfile_in(dir)
}

pub fn keep_mode(temp: &NamedTempFile, dest: &Path) -> io::Result<()> {
    match dest.metadata() {
        Ok(metadata) => std::fs::set_permissions(temp.path(), metadata.permissions()),
        Err(_) => Ok(()),
    }
}
