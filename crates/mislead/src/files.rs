use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Refuse input/output, config/output and output/mapping aliases, including
/// symlinks, hardlinks and names referring to the same not-yet-created file.
pub fn ensure_distinct(paths: &[&Path]) -> io::Result<()> {
    for (index, left) in paths.iter().enumerate() {
        if left.as_os_str() == "-" {
            continue;
        }
        for right in &paths[index + 1..] {
            if right.as_os_str() == "-" {
                continue;
            }
            let same_existing = match (fs::metadata(left), fs::metadata(right)) {
                (Ok(_), Ok(_)) => same_file::is_same_file(left, right)?,
                (Err(e), _) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                (_, Err(e)) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => false,
            };
            if same_existing || normalized(left)? == normalized(right)? {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "paths must be distinct: {} and {}",
                        left.display(),
                        right.display()
                    ),
                ));
            }
        }
    }
    Ok(())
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
        assert!(ensure_distinct(&[&a, &b]).is_err());
        let x = dir.path().join("new");
        let y = dir.path().join("./new");
        assert!(ensure_distinct(&[&x, &y]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_dangling_output_symlink() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("mapping.json");
        let output = dir.path().join("output.ll");
        symlink(&target, &output).unwrap();
        assert!(ensure_distinct(&[&output, &target]).is_err());
    }
}
