//! DeepSeek Harness has no settings file with hooks: everything is a plugin. Ours is one JavaScript file. The patch list in
//! DSH's home folder, which applies to every profile, loads it.
use std::path::{Path, PathBuf};

pub const PLUGIN: &str = include_str!("../assets/dsh-approval.mjs");
/// DSH resolves the name against the folder of the patch list.
const ENTRY: &str = "- insert:\n    - id: vibe-remote-approval\n      name: './vibe-remote/approval.mjs'\n";
const BEGIN: &str = "# >>> vibe-remote";
const END: &str = "# <<< vibe-remote";

pub fn file() -> PathBuf {
    let home = std::env::var_os("DSH_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    home.unwrap_or_else(|| crate::paths::home_dir().join(".dsh")).join("cordis.patch.yml")
}

pub fn plugin_file(patches: &Path) -> PathBuf {
    patches.with_file_name("vibe-remote").join("approval.mjs")
}

pub fn addition() -> String {
    format!("{BEGIN}\n{ENTRY}{END}\n")
}

/// Splits off our lines. The file is edited as text, so the user's comments and expressions stay as they are.
fn split(text: &str) -> Result<(String, Option<String>), String> {
    let (mut rest, mut ours, mut inside) = (String::new(), None::<String>, false);
    for line in text.split_inclusive('\n') {
        match line.trim_end() {
            BEGIN if !inside && ours.is_none() => {
                inside = true;
                ours = Some(line.into());
            }
            END if inside => {
                inside = false;
                ours.as_mut().unwrap().push_str(line);
            }
            BEGIN | END => return Err("VibeRemote 的标记不完整，没有改动它".into()),
            _ if inside => ours.as_mut().unwrap().push_str(line),
            _ => rest.push_str(line),
        }
    }
    if inside {
        return Err("VibeRemote 的标记不完整，没有改动它".into());
    }
    Ok((rest, ours))
}

/// Ours can only follow a list whose items start at the left edge.
fn can_append(text: &str) -> bool {
    let mut lines = text.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let item = |l: &str| l == "-" || l.starts_with("- ");
    match lines.next() {
        None => true,
        Some(first) => item(first) && lines.all(|l| item(l) || l.starts_with(' ')),
    }
}

pub fn is_connected(text: &str) -> Result<bool, String> {
    Ok(split(text)?.1.is_some())
}

pub fn is_current(text: &str, plugin: Option<&str>) -> bool {
    let ours = split(text).ok().and_then(|(_, ours)| ours).map(|o| o.replace("\r\n", "\n"));
    ours.is_some_and(|o| o.trim_end() == addition().trim_end()) && plugin == Some(PLUGIN)
}

pub fn add(text: &str) -> Result<String, String> {
    let (mut rest, _) = split(text)?;
    if !can_append(&rest) {
        return Err("现有内容不是预期的列表格式，没有改动它".into());
    }
    if !rest.is_empty() && !rest.ends_with('\n') {
        rest.push('\n');
    }
    Ok(rest + &addition())
}

/// `None`: nothing of ours in it. An empty result means that the file has to go, because DSH refuses to start with an
/// empty one.
pub fn remove(text: &str) -> Result<Option<String>, String> {
    let (rest, ours) = split(text)?;
    Ok(ours.map(|_| if rest.trim().is_empty() { String::new() } else { rest }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_and_removing_restores_the_text() {
        let original = "# mine\n- id: hmr\n  disabled: !!js \"a && b\"\n\n- insert:\n    - id: hello\n      name: './x.mjs'\n";
        let with = add(original).unwrap();
        assert!(with.starts_with(original) && with.ends_with(&addition()));
        assert_eq!(add(&with).unwrap(), with, "adding twice adds one entry");
        assert!(is_connected(&with).unwrap() && !is_connected(original).unwrap());
        assert!(is_current(&with, Some(PLUGIN)) && !is_current(&with, Some("old")) && !is_current(&with, None));
        assert!(is_current(&with.replace('\n', "\r\n"), Some(PLUGIN)));
        assert_eq!(remove(&with).unwrap().unwrap(), original);
        assert_eq!(remove(original).unwrap(), None);
        // Text that follows ours stays too.
        assert_eq!(remove(&format!("{with}- id: later\n")).unwrap().unwrap(), format!("{original}- id: later\n"));
    }

    #[test]
    fn a_new_file_is_empty_again_afterwards() {
        assert_eq!(remove(&add("").unwrap()).unwrap().unwrap(), "");
        assert!(add("- id: a").unwrap().starts_with("- id: a\n# >>>"));
    }

    #[test]
    fn other_layouts_are_refused() {
        for text in ["[]\n", "a: 1\n", "---\n- id: a\n", "  - id: a\n", "- id: a\n...\n", "# >>> vibe-remote\n- id: a\n", "# <<< vibe-remote\n"] {
            assert!(add(text).is_err(), "{text}");
        }
    }
}
