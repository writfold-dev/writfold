use super::*;
use crate::testdir::Dir;
use std::sync::mpsc;
use std::time::Duration;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// What `open` says, which it must say at once.
fn at_once(
    path: &Path,
    open: fn(&Path) -> io::Result<File>,
) -> Result<io::Result<File>, mpsc::RecvTimeoutError> {
    let (send, said) = mpsc::channel();
    let path = path.to_owned();
    std::thread::spawn(move || send.send(open(&path)));
    said.recv_timeout(Duration::from_secs(20))
}

fn said(
    path: &Path,
    open: fn(&Path) -> io::Result<File>,
) -> Result<String, mpsc::RecvTimeoutError> {
    Ok(at_once(path, open)?.map_or_else(|why| why.to_string(), |_| "opened".to_owned()))
}

/// The open alone, as it meets a name another took after it was looked at.
fn swapped(path: &Path) -> io::Result<File> {
    opened(path, OFlags::empty())
}

#[test]
fn a_pipe_and_a_device_are_refused_and_a_link_to_a_file_is_read() -> TestResult {
    let dir = Dir::new("regular")?;
    let at = |name: &str| dir.join(name);
    rustix::fs::mkfifoat(rustix::fs::CWD, at("pipe"), Mode::RUSR | Mode::WUSR)?;
    std::fs::write(at("file"), "held\n")?;
    std::os::unix::fs::symlink("pipe", at("to-pipe"))?;
    std::os::unix::fs::symlink("file", at("to-file"))?;
    // A writer waits until the pipe is opened to be read, which no refusal
    // does: opening what is no file can act, on a device as on a pipe.
    let (send, joined) = mpsc::channel();
    let pipe = at("pipe");
    std::thread::spawn(move || send.send(std::fs::File::options().write(true).open(pipe)));
    for name in ["pipe", "to-pipe"] {
        assert_eq!(said(&at(name), open_regular_file)?, "not a regular file");
    }
    assert_eq!(
        said(Path::new("/dev/null"), open_regular_file)?,
        "not a regular file"
    );
    let waits = joined.recv_timeout(Duration::from_millis(300));
    assert!(waits.is_err(), "the pipe was opened to be read");
    let _reader = opened(&at("pipe"), OFlags::empty());
    joined.recv_timeout(Duration::from_secs(20))??;
    assert_eq!(said(&at("pipe"), swapped)?, "not a regular file");
    assert_eq!(said(&at("to-file"), open_regular_file)?, "opened");
    assert_eq!(said(&at("file"), open_regular_file_unlinked)?, "opened");
    assert_eq!(
        said(&at("to-file"), open_regular_file_unlinked)?,
        "not a regular file"
    );
    assert_eq!(read_file_to_string(&at("to-file"))?, "held\n");
    let refused = read_file(&at("to-pipe")).map_err(|why| why.to_string());
    assert_eq!(refused, Err("not a regular file".to_owned()));
    let big = std::fs::File::create(at("big"))?;
    big.set_len(MOST + 1)?;
    let refused = read_file(&at("big")).map_err(|why| why.kind());
    assert_eq!(refused, Err(io::ErrorKind::FileTooLarge));
    let folder = said(dir.path(), open_regular_file)?;
    assert!(folder.starts_with("Is a directory"), "{folder}");
    Ok(())
}
