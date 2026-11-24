// Embeds the source versions of this plugin and of the rupta port it links
// (VERIFOPT_VERSION, RUPTA_VERSION): `<short commit>`, or
// `<short commit>+dirty.<hash of the uncommitted diff>` when tracked files
// differ from it - so every stats file names exactly what produced it.
use std::path::Path;
use std::process::Command;

fn version(dir: &Path) -> String {
    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let Some(commit) = git(&["rev-parse", "--short=10", "HEAD"]) else { return "unknown".into() };
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    if !dirty {
        return commit;
    }
    // A content hash of the uncommitted changes: two dirty builds of the same
    // commit with different changes get different versions.
    let diff = Command::new("git").arg("-C").arg(dir).args(["diff", "HEAD"]).output().map(|o| o.stdout).unwrap_or_default();
    let hash = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        diff.hash(&mut h);
        h.finish()
    };
    format!("{commit}+dirty.{:08x}", hash as u32)
}

fn main() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = here.parent().unwrap();
    let rupta = repo.parent().unwrap().join("rupta-port");
    println!("cargo:rustc-env=VERIFOPT_VERSION={}", version(repo));
    println!("cargo:rustc-env=RUPTA_VERSION={}", version(&rupta));
    for p in [here.join("src"), repo.join(".git/HEAD"), repo.join(".git/index"), rupta.join("src"), rupta.join(".git")] {
        println!("cargo:rerun-if-changed={}", p.display());
    }
}
