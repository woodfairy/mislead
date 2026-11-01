use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// A location's meaning is determined by its caller, not its spelling.
#[derive(Clone, Copy)]
pub enum Location<'a> {
    File(&'a Path),
    Stdin,
    Stdout,
    Stderr,
}

/// Refuse aliases between active outputs and inputs or other active outputs.
pub fn ensure_distinct(inputs: &[Location<'_>], outputs: &[Location<'_>]) -> io::Result<()> {
    for (index, output) in outputs.iter().enumerate() {
        for other in inputs.iter().chain(&outputs[index + 1..]) {
            if aliases(*output, *other)? {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "input and output locations must be distinct",
                ));
            }
        }
    }
    Ok(())
}

/// Test a location against the process's actual stdout, including redirection.
pub fn is_stdout(location: Location<'_>) -> io::Result<bool> {
    aliases(location, Location::Stdout)
}

/// Test whether writing to stderr would modify an existing location.
pub fn is_stderr(location: Location<'_>) -> io::Result<bool> {
    if matches!(location, Location::Stdin) {
        use std::io::IsTerminal;
        if io::stdin().is_terminal() {
            return Ok(false);
        }
    }
    match (metadata(location)?, metadata(Location::Stderr)?) {
        (Some(a), Some(b)) => same_identity(location, Location::Stderr, &a, &b),
        _ => Ok(false),
    }
}

fn aliases(left: Location<'_>, right: Location<'_>) -> io::Result<bool> {
    if matches!(
        (left, right),
        (Location::Stdout, Location::Stdout) | (Location::Stderr, Location::Stderr)
    ) {
        return Ok(true);
    }
    if matches!(left, Location::Stdin) || matches!(right, Location::Stdin) {
        use std::io::IsTerminal;
        if io::stdin().is_terminal() {
            return Ok(false);
        }
    }
    match (metadata(left)?, metadata(right)?) {
        (Some(a), Some(b)) => same_identity(left, right, &a, &b),
        (None, None) => match (left, right) {
            (Location::File(a), Location::File(b)) => Ok(normalized(a)? == normalized(b)?),
            _ => Ok(false),
        },
        (None, Some(_)) => {
            if let Location::File(path) = left {
                normalized(path)?;
            }
            Ok(false)
        }
        (Some(_), None) => {
            if let Location::File(path) = right {
                normalized(path)?;
            }
            Ok(false)
        }
    }
}

fn metadata(location: Location<'_>) -> io::Result<Option<fs::Metadata>> {
    let result = match location {
        Location::File(path) => file_metadata(path),
        Location::Stdin => same_file::Handle::stdin()?.as_file().metadata(),
        Location::Stdout => same_file::Handle::stdout()?.as_file().metadata(),
        Location::Stderr => same_file::Handle::stderr()?.as_file().metadata(),
    };
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(target_os = "macos")]
fn file_metadata(path: &Path) -> io::Result<fs::Metadata> {
    // On macOS /dev/fd/N is a devfs entry whose stat device differs from
    // fstat(N). Resolve descriptor paths to the actual descriptor identity.
    if let Ok(canonical) = fs::canonicalize(path) {
        if canonical.parent() == Some(Path::new("/dev/fd")) {
            let handle = match canonical.file_name().and_then(|name| name.to_str()) {
                Some("0") => Some(same_file::Handle::stdin()?),
                Some("1") => Some(same_file::Handle::stdout()?),
                Some("2") => Some(same_file::Handle::stderr()?),
                Some(_) => {
                    let file = fs::OpenOptions::new()
                        .read(true)
                        .open(path)
                        .or_else(|_| fs::OpenOptions::new().write(true).open(path))?;
                    return file.metadata();
                }
                None => None,
            };
            if let Some(handle) = handle {
                return handle.as_file().metadata();
            }
        }
    }
    fs::metadata(path)
}

#[cfg(not(target_os = "macos"))]
fn file_metadata(path: &Path) -> io::Result<fs::Metadata> {
    fs::metadata(path)
}

#[cfg(unix)]
fn same_identity(
    _left: Location<'_>,
    _right: Location<'_>,
    a: &fs::Metadata,
    b: &fs::Metadata,
) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(a.dev() == b.dev() && a.ino() == b.ino())
}

#[cfg(not(unix))]
fn same_identity(
    left: Location<'_>,
    right: Location<'_>,
    _a: &fs::Metadata,
    _b: &fs::Metadata,
) -> io::Result<bool> {
    fn handle(location: Location<'_>) -> io::Result<same_file::Handle> {
        match location {
            Location::File(path) => same_file::Handle::from_path(path),
            Location::Stdin => same_file::Handle::stdin(),
            Location::Stdout => same_file::Handle::stdout(),
            Location::Stderr => same_file::Handle::stderr(),
        }
    }
    Ok(handle(left)? == handle(right)?)
}

fn normalized(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(p) => Ok(p),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("dangling symlink is not a safe path: {}", path.display()),
                ));
            }
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let name = path.file_name().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "path has no file name")
            })?;
            Ok(fs::canonicalize(parent)?.join(name))
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protects_hardlinks_and_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("config");
        let b = dir.path().join("same");
        fs::write(&a, "secret").unwrap();
        fs::hard_link(&a, &b).unwrap();
        assert!(ensure_distinct(&[Location::File(&a)], &[Location::File(&b)]).is_err());
        let x = dir.path().join("new");
        let y = dir.path().join("./new");
        assert!(ensure_distinct(&[Location::File(&x)], &[Location::File(&y)]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_dangling_output_symlink() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("mapping.json");
        let output = dir.path().join("output.ll");
        symlink(&target, &output).unwrap();
        assert!(ensure_distinct(&[Location::File(&output)], &[Location::File(&target)]).is_err());
    }
}
