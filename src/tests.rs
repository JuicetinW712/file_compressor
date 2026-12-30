use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::PathBuf;

use crate::{fileops, lzss::LZSS};

/// A directory for a test's files, deleted when dropped
pub struct TempDir(PathBuf);

impl TempDir {
    /// `name` must be unique to the test
    pub fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir()
            .join(format!("file_compressor_{}_{}", name, std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lzss_file_round_trip() {
    let dir = TempDir::new("lzss_files");
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/green.txt");
    let (encoded, decoded) = (dir.path("out.txt"), dir.path("out-decoded.txt"));

    let mut output = fileops::create_file(&encoded).unwrap();
    LZSS::write_output(&mut File::open(source).unwrap(), &mut output).unwrap();

    let mut output = fileops::create_file(&decoded).unwrap();
    LZSS::read_input(&mut File::open(&encoded).unwrap(), &mut output).unwrap();

    assert_eq!(fs::read(source).unwrap(), fs::read(&decoded).unwrap());
}

#[test]
fn create_file_does_not_overwrite() {
    let dir = TempDir::new("create_file");
    let path = dir.path("file");
    fs::write(&path, "data").unwrap();

    let error = fileops::create_file(&path).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&path).unwrap(), b"data");
}
