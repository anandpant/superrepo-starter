use std::{error::Error, io::ErrorKind, path::Path};

pub fn short_path(path: &Path) -> String {
    if let Some(home) = dirs::home_dir()
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return Path::new("~").join(rest).display().to_string();
    }
    path.display().to_string()
}

pub fn file_cause(error: &(dyn Error + 'static)) -> String {
    let mut root = error;
    while let Some(next) = root.source() {
        root = next;
    }
    let Some(io) = root.downcast_ref::<std::io::Error>() else {
        return sentence(&root.to_string());
    };
    match io.kind() {
        ErrorKind::NotFound => "The folder doesn’t exist.".into(),
        ErrorKind::PermissionDenied => "Mallard isn’t allowed to write there.".into(),
        ErrorKind::NotADirectory => "Part of the path is a file, not a folder.".into(),
        ErrorKind::IsADirectory => "A folder already has that name.".into(),
        ErrorKind::AlreadyExists => "A file already has that name.".into(),
        ErrorKind::StorageFull => "The disk is full.".into(),
        ErrorKind::ReadOnlyFilesystem => "The disk is read-only.".into(),
        kind => sentence(&kind.to_string()),
    }
}

pub fn json_cause(error: &serde_json::Error) -> &'static str {
    match error.classify() {
        serde_json::error::Category::Eof => "The file is incomplete.",
        serde_json::error::Category::Syntax => "The file isn’t valid JSON.",
        serde_json::error::Category::Data => "The file doesn’t match this version of Mallard.",
        serde_json::error::Category::Io => "The file couldn’t be read.",
    }
}

fn sentence(text: &str) -> String {
    let text = text
        .split(" (os error")
        .next()
        .unwrap_or(text)
        .trim_end_matches('.');
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn causes_drop_os_codes_and_inner_paths() {
        let inner = std::io::Error::from(ErrorKind::NotADirectory);
        let wrapped = anyhow::Error::new(inner).context("/var/folders/x/tmpEdd6t");
        assert_eq!(
            file_cause(wrapped.as_ref()),
            "Part of the path is a file, not a folder."
        );
        let other = std::io::Error::from_raw_os_error(35);
        assert!(!file_cause(&other).contains("os error"));
        let json = serde_json::from_str::<serde_json::Value>("incomplete session").unwrap_err();
        assert_eq!(json_cause(&json), "The file isn’t valid JSON.");
    }

    #[test]
    fn home_is_written_as_a_tilde() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(
            short_path(&home.join("Downloads/query-1.csv")),
            Path::new("~/Downloads/query-1.csv").display().to_string()
        );
        assert_eq!(short_path(Path::new("/tmp/a.csv")), "/tmp/a.csv");
    }
}
