use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub(super) fn clipboard(id: &str, paths: &[PathBuf]) -> Result<String, String> {
    let markdown = id == "smart.markdown";
    let parts = paths
        .iter()
        .map(|path| {
            let text = path.to_str().ok_or("The path is not Unicode.")?;
            if text.chars().any(char::is_control) {
                return Err("The path contains control characters.".into());
            }
            if markdown {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let mut label = String::new();
                for c in name.chars() {
                    if matches!(
                        c,
                        '[' | ']' | '\\' | '*' | '_' | '<' | '>' | '&' | '\u{60}' | '~'
                    ) {
                        label.push('\\');
                    }
                    label.push(c);
                }
                let url = url::Url::from_file_path(path).map_err(|_| "Cannot build a file URL.")?;
                Ok(format!("[{label}](<{url}>)"))
            } else {
                // PowerShell recognizes typographic single quotes as delimiters too.
                #[cfg(windows)]
                let escaped = {
                    let mut out = String::new();
                    for c in text.chars() {
                        if matches!(c, '\'' | '‘' | '’' | '‚' | '‛') {
                            out.push(c);
                        }
                        out.push(c);
                    }
                    out
                };
                #[cfg(not(windows))]
                let escaped = text.replace('\'', "'\\''");
                Ok(format!("'{escaped}'"))
            }
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(parts.join(if markdown { "\n" } else { " " }))
}

pub(super) fn relative(paths: &[PathBuf], base: &Path) -> Result<String, String> {
    if !base.is_absolute()
        || base
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err("Enter an absolute folder without .. segments.".into());
    }
    paths
        .iter()
        .map(|p| {
            let diff = pathdiff::diff_paths(p, base)
                .filter(|p| !p.is_absolute())
                .ok_or("Choose a folder on the same volume.")?;
            if diff.as_os_str().is_empty() {
                return Ok(".".to_owned());
            }
            diff.into_os_string()
                .into_string()
                .map_err(|_| "The path is not Unicode.".to_string())
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|lines| lines.join("\n"))
}

fn open(path: &Path) -> Result<File, String> {
    if !path.is_file() {
        return Err(format!("Select a regular file. {}", path.display()));
    }
    File::open(path).map_err(|e| format!("{} · {e}", path.display()))
}

pub(super) fn preview(path: &Path) -> Result<String, String> {
    const LIMIT: usize = 32 * 1024;
    let file = open(path)?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut bytes = vec![];
    file.take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let truncated = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let mut out = format!("{}\n{size} bytes\n\n", path.display());
    if !bytes.contains(&0)
        && std::str::from_utf8(&bytes)
            .map_or_else(|e| truncated && e.error_len().is_none(), |_| true)
    {
        out.push_str(&String::from_utf8_lossy(&bytes));
        if truncated {
            out.push_str("\n… First 32 KiB only.");
        }
    } else {
        out.push_str("Binary preview · first 256 bytes at most\n");
        for (index, row) in bytes.chunks(16).take(16).enumerate() {
            out.push_str(&format!("{:04x}  {row:02x?}\n", index * 16));
        }
    }
    Ok(out)
}

fn chunk(file: &mut impl Read, bytes: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < bytes.len() {
        let count = file.read(&mut bytes[n..])?;
        if count == 0 {
            break;
        }
        n += count;
    }
    Ok(n)
}

pub(super) fn compare(a: &Path, b: &Path) -> Result<String, String> {
    let (left, right) = (open(a)?, open(b)?);
    let snapshot = |file: &File| {
        file.metadata()
            .map(|info| super::files::Snapshot::from(&info))
            .map_err(|e| e.to_string())
    };
    let before = (snapshot(&left)?, snapshot(&right)?);
    let summary = compare_contents(&left, &right)?;
    if before != (snapshot(&left)?, snapshot(&right)?) {
        return Err("File contents changed during comparison. Compare again.".into());
    }
    Ok(format!(
        "A  {}\nB  {}\n\n{summary}",
        a.display(),
        b.display()
    ))
}

fn compare_contents(mut left: &File, mut right: &File) -> Result<String, String> {
    let (mut x, mut y) = (vec![0; 65536], vec![0; 65536]);
    let mut offset = 0u64;
    loop {
        let n = chunk(&mut left, &mut x).map_err(|e| e.to_string())?;
        let m = chunk(&mut right, &mut y).map_err(|e| e.to_string())?;
        if x[..n] != y[..m] {
            let index = x[..n]
                .iter()
                .zip(&y[..m])
                .take_while(|(l, r)| l == r)
                .count();
            let value =
                |byte: Option<&u8>| byte.map_or("end of file".into(), |v| format!("0x{v:02X}"));
            return Ok(format!(
                "First difference at byte {} (zero-based)\nA  {}\nB  {}",
                offset + index as u64,
                value(x[..n].get(index)),
                value(y[..m].get(index))
            ));
        }
        if n == 0 {
            return Ok(format!("Identical contents · {offset} bytes"));
        }
        offset += n as u64;
    }
}
