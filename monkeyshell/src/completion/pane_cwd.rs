use std::path::{Path, PathBuf};

fn osc7_directory(osc7: Option<&str>) -> Option<PathBuf> {
    let path = PathBuf::from(osc7?);
    path.is_dir().then_some(path)
}

fn linux_process_cwd(proc_root: &Path, pid: u32) -> Option<PathBuf> {
    let path = std::fs::read_link(proc_root.join(pid.to_string()).join("cwd")).ok()?;
    path.is_dir().then_some(path)
}

pub(crate) fn pane_cwd(osc7: Option<&str>, shell_pid: u32, proc_root: &Path) -> Option<PathBuf> {
    osc7_directory(osc7).or_else(|| linux_process_cwd(proc_root, shell_pid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    #[test]
    fn osc7_wins_when_it_names_an_existing_directory() {
        let dir = TestDir::new("cwd-osc7");
        let proc = TestDir::new("cwd-osc7-proc");
        assert_eq!(pane_cwd(dir.path().to_str(), 1, proc.path()), Some(dir.path().to_path_buf()));
    }

    #[cfg(unix)]
    #[test]
    fn without_osc7_the_process_directory_is_read_from_the_injected_proc_root() {
        let target = TestDir::new("cwd-target");
        let proc = TestDir::new("cwd-proc");
        std::fs::create_dir_all(proc.path().join("42")).unwrap();
        std::os::unix::fs::symlink(target.path(), proc.path().join("42").join("cwd")).unwrap();
        assert_eq!(pane_cwd(None, 42, proc.path()), Some(target.path().to_path_buf()));
        assert_eq!(pane_cwd(Some("/nonexistent/dir-x"), 42, proc.path()), Some(target.path().to_path_buf()));
        assert_eq!(pane_cwd(None, 43, proc.path()), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_link_gives_nothing() {
        let proc = TestDir::new("cwd-dangling");
        std::fs::create_dir_all(proc.path().join("7")).unwrap();
        std::os::unix::fs::symlink("/nonexistent/gone", proc.path().join("7").join("cwd")).unwrap();
        assert_eq!(pane_cwd(None, 7, proc.path()), None);
    }
}
