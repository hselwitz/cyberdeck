//! Small local text documents. Never follow a symlink or replace a file changed by another writer.
use super::File;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

const LIMIT: u64 = 512 * 1024;

impl File {
    pub(super) fn target(&self) -> io::Result<PathBuf> {
        let root = Path::new(&self.dir).canonicalize()?;
        let mut path = root.clone();
        for part in Path::new(&self.path).components() {
            let Component::Normal(name) = part else {
                return Err(io::Error::other("Not a project file"));
            };
            if name.eq_ignore_ascii_case(".git") {
                return Err(io::Error::other("Git metadata is read-only"));
            }
            path.push(name);
            if path.is_symlink() {
                return Err(io::Error::other("Symbolic links are read-only"));
            }
        }
        if path == root || !path.parent().is_some_and(Path::is_dir) {
            return Err(io::Error::other("Missing parent folder"));
        }
        Ok(path)
    }

    pub(super) fn read(&self) -> io::Result<String> {
        let path = self.target()?;
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() || meta.len() > LIMIT {
            return Err(io::Error::other(
                "Editing supports text files up to 512 KiB",
            ));
        }
        let text = fs::read_to_string(path)?;
        validate(&text)?;
        Ok(text)
    }

    pub(super) fn replace(
        &self,
        expected: Option<&str>,
        text: &str,
        executable: bool,
    ) -> io::Result<()> {
        validate(text)?;
        let path = self.target()?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(if executable { 0o700 } else { 0o600 });
        }
        let tmp = path.with_file_name(format!(
            ".cyberdeck-{}",
            opencode_kit::client::browser_rpc::uuid_v4()
        ));
        let mut output = options.open(&tmp)?;
        let result = (|| {
            output.write_all(text.as_bytes())?;
            if let Some(expected) = expected {
                let meta = fs::symlink_metadata(&path)?;
                if meta.permissions().readonly() {
                    return Err(io::Error::other("This file is read-only"));
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if meta.nlink() > 1 {
                        return Err(io::Error::other("Hard links are read-only"));
                    }
                }
                output.set_permissions(meta.permissions())?;
                if self.read()? != expected {
                    return Err(io::Error::other(
                        "File changed on disk. Local edits are paused.",
                    ));
                }
                return fs::rename(&tmp, &path);
            }
            // A restored deletion must not overwrite a replacement created during review.
            fs::hard_link(&tmp, &path)
        })();
        if expected.is_none() || result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

fn validate(text: &str) -> io::Result<()> {
    if text.len() as u64 > LIMIT || text.contains('\0') {
        return Err(io::Error::other(
            "Only UTF-8 text up to 512 KiB can be edited",
        ));
    }
    Ok(())
}
