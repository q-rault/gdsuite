//! `gdsuite update`: replaces this gdsuite with the latest release, checked
//! against the SHA-256 its `download.cfg` lists, as install.sh does. Only
//! when asked: gdsuite never looks for updates on its own.
//!
//! The download goes through `curl` (on Windows 10 and later too), which
//! follows HTTPS_PROXY, and the archive is unpacked with `tar`, which reads
//! the Windows zip as well: gdsuite itself has no HTTPS client.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Channel {
    Stable,
    Nightly,
}

impl Channel {
    pub fn installed(version: &str) -> Self {
        if version.contains("-nightly.") {
            Self::Nightly
        } else {
            Self::Stable
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }

    fn manifest(self) -> &'static str {
        match self {
            Self::Stable => {
                "https://github.com/q-rault/gdsuite/releases/latest/download/download.cfg"
            }
            Self::Nightly => {
                "https://github.com/q-rault/gdsuite/releases/download/nightly/download.cfg"
            }
        }
    }

    pub fn should_install(self, current: &str, target: &str) -> bool {
        Self::installed(target) == self
            && (Self::installed(current) != self || crate::editor_addon::is_newer(target, current))
    }
}

const PROGRAM: &str = if cfg!(windows) {
    "gdsuite.exe"
} else {
    "gdsuite"
};

/// The latest release's archive for this computer.
#[derive(Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    url: String,
    file: String,
    sha256: String,
}

/// The release archive gdsuite is built as for this computer.
fn target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-musl"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        // Windows on Arm runs the x86_64 build.
        ("windows", _) => Some("x86_64-pc-windows-msvc"),
        _ => None,
    }
}

/// The latest release, from its download.cfg.
pub fn latest(work: &Path, channel: Channel) -> Result<Release> {
    let target = target().context("there is no gdsuite release for this computer")?;
    let path = work.join("download.cfg");
    fetch(channel.manifest(), &path)?;
    let text = fs::read_to_string(&path).context("failed to read the release's download.cfg")?;
    let release = parse(&text, target)
        .with_context(|| format!("the latest release has no gdsuite for {target}"))?;
    if Channel::installed(&release.version) != channel
        || (channel == Channel::Stable && release.version.contains('-'))
    {
        bail!(
            "unexpected version {} in the {} channel",
            release.version,
            channel.name()
        );
    }
    Ok(release)
}

/// The `[release]` and `[target]` values of a download.cfg.
fn parse(text: &str, target: &str) -> Option<Release> {
    let mut section = "";
    let mut values = std::collections::HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
        } else if let Some((key, value)) = line.split_once('=')
            && (section == "release" || section == target)
        {
            values.insert(
                (section == "release", key.trim()),
                value.trim().trim_matches('"'),
            );
        }
    }
    let version = values.get(&(true, "version"))?.to_string();
    Some(Release {
        url: values
            .get(&(true, "url"))
            .map(|url| url.to_string())
            .unwrap_or_else(|| {
                format!("https://github.com/q-rault/gdsuite/releases/download/v{version}/")
            }),
        version,
        file: values.get(&(false, "file"))?.to_string(),
        sha256: values.get(&(false, "sha256"))?.to_lowercase(),
    })
}

fn fetch(url: &str, to: &Path) -> Result<()> {
    let status = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-o"])
        .arg(to)
        .arg(url)
        .status()
        .context("gdsuite update needs curl, which wasn't found")?;
    if !status.success() {
        bail!("could not download {url}");
    }
    Ok(())
}

/// Where the new gdsuite goes: in place of this one, or, for the gdsuite the
/// editor addon downloaded (`gdsuite/<version>/gdsuite` in Godot's data
/// folder), in a folder of its own version next to it, where the addon looks.
pub fn destination(exe: &Path, current: &str, new: &str) -> Result<PathBuf> {
    let parent = exe.parent().context("this gdsuite is in no folder")?;
    let in_cargo = parent.ends_with(".cargo/bin")
        || std::env::var_os("CARGO_HOME")
            .is_some_and(|home| parent == Path::new(&home).join("bin"));
    if in_cargo {
        bail!("this gdsuite was installed with cargo: run `cargo install gdsuite` to update it");
    }
    let editor_copy = parent.file_name().is_some_and(|name| name == current)
        && parent
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == "gdsuite");
    Ok(if editor_copy {
        parent.with_file_name(new).join(PROGRAM)
    } else {
        exe.to_path_buf()
    })
}

/// Downloads `release`, checks it, and puts its program at `to`.
pub fn install(release: &Release, work: &Path, to: &Path) -> Result<()> {
    let archive = work.join(&release.file);
    fetch(&format!("{}{}", release.url, release.file), &archive)?;
    let bytes = fs::read(&archive).context("failed to read the download")?;
    let got = format!("{:x}", Sha256::digest(&bytes));
    if got != release.sha256 {
        bail!(
            "{} has SHA-256 {got}, not {}: nothing was installed",
            release.file,
            release.sha256
        );
    }
    let unpacked = work.join("unpacked");
    fs::create_dir_all(&unpacked)?;
    let status = Command::new("tar")
        .arg(if release.file.ends_with(".zip") {
            "-xf"
        } else {
            "-xzf"
        })
        .arg(&archive)
        .arg("-C")
        .arg(&unpacked)
        .status()
        .context("gdsuite update needs tar, which wasn't found")?;
    let program = unpacked.join(PROGRAM);
    if !status.success() || !program.exists() {
        bail!("could not unpack {}", release.file);
    }
    put(&program, to)
}

/// Moves `program` to `to`, replacing what is there. A running program can't
/// be overwritten on Windows, but it can be renamed out of the way.
fn put(program: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let new = to.with_file_name(format!("{PROGRAM}.new"));
    fs::copy(program, &new).with_context(|| format!("failed to write {}", new.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
    }
    if cfg!(windows) && to.exists() {
        let old = to.with_file_name(format!("{PROGRAM}.old"));
        let _ = fs::remove_file(&old);
        fs::rename(to, &old).with_context(|| format!("failed to move {}", to.display()))?;
    }
    fs::rename(&new, to).with_context(|| format!("failed to write {}", to.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "; Written by scripts/addon_zip.py\n\n[release]\n\nversion=\"0.19.0\"\nurl=\"https://example.com/v0.19.0/\"\n\n[x86_64-apple-darwin]\n\nfile=\"gdsuite-v0.19.0-x86_64-apple-darwin.tar.gz\"\nsha256=\"ABC\"\nsize=1\n\n[aarch64-apple-darwin]\n\nfile=\"arm.tar.gz\"\nsha256=\"def\"\n";

    #[test]
    fn updates_within_a_channel_and_allows_explicit_switches() {
        let nightly = "0.19.1-nightly.20261213.9.1";
        let next = "0.19.1-nightly.20261213.10.1";
        assert_eq!(Channel::installed(nightly), Channel::Nightly);
        assert_eq!(Channel::installed("0.19.1-rc.1"), Channel::Stable);
        assert!(Channel::Nightly.should_install(nightly, next));
        assert!(!Channel::Nightly.should_install(next, nightly));
        assert!(!Channel::Nightly.should_install(next, next));
        assert!(Channel::Stable.should_install(next, "0.19.0"));
        assert!(Channel::Nightly.should_install("0.20.0", next));
        assert!(!Channel::Stable.should_install("0.20.0", "0.19.0"));
        assert!(!Channel::Stable.should_install("0.19.0", next));
    }

    #[test]
    fn reads_the_release_of_this_target() {
        let release = parse(CFG, "aarch64-apple-darwin").unwrap();
        assert_eq!(
            release,
            Release {
                version: "0.19.0".into(),
                url: "https://example.com/v0.19.0/".into(),
                file: "arm.tar.gz".into(),
                sha256: "def".into(),
            }
        );
        assert_eq!(parse(CFG, "x86_64-apple-darwin").unwrap().sha256, "abc");
        assert!(parse(CFG, "x86_64-unknown-linux-musl").is_none());
    }

    #[test]
    fn puts_the_editor_copy_in_its_version_folder() {
        let data = Path::new("/data/gdsuite/0.18.0").join(PROGRAM);
        assert_eq!(
            destination(&data, "0.18.0", "0.19.0").unwrap(),
            Path::new("/data/gdsuite/0.19.0").join(PROGRAM)
        );
        let local = Path::new("/home/me/.local/bin").join(PROGRAM);
        assert_eq!(destination(&local, "0.18.0", "0.19.0").unwrap(), local);
        let cargo = Path::new("/home/me/.cargo/bin").join(PROGRAM);
        assert!(destination(&cargo, "0.18.0", "0.19.0").is_err());
    }

    #[test]
    fn replaces_the_program() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("downloaded");
        let to = dir.path().join("bin").join(PROGRAM);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(&to, "old").unwrap();
        fs::write(&program, "new").unwrap();
        put(&program, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");
        assert!(!to.with_file_name(format!("{PROGRAM}.new")).exists());
    }
}
