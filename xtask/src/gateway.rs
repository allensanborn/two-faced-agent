//! cargo xtask up | down
//!
//! One local OpenShell development gateway for every lab, kept inside the clone.
//! `up` builds the CLI, gateway and Docker driver from pinned commits into the git-ignored
//! `.tools/openshell/real` (once), makes TLS material, starts the gateway in the
//! background with the sandbox images pinned to the same commit, and registers it. `.tools/openshell/bin/openshell` is a wrapper
//! that keeps the CLI's registration in `.tools/openshell/config`, so nothing
//! under `~/.config` changes. Every xtask command puts that wrapper first on
//! PATH, and so does `devbox shell`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{capture, must, quiet, wait_until};

const ENDPOINT: &str = "https://127.0.0.1:17670";
const NAME: &str = "two-faced";

fn home() -> PathBuf {
    std::env::current_dir().expect("cwd").join(".tools/openshell")
}

/// The gateway binds a Unix socket under its state directory; macOS allows 104 bytes in all.
fn state_dir(root: &Path) -> String {
    let local = root.join(".scratch/os").to_string_lossy().into_owned();
    if local.len() <= 62 { local } else { format!("{}/.cache/two-faced-agent/os", std::env::var("HOME").unwrap_or_default()) }
}

/// Puts the lab's own `openshell` first on PATH for this process and what it starts.
pub fn use_local() {
    let bin = home().join("bin");
    if bin.join("openshell").exists() {
        let path = std::env::var("PATH").unwrap_or_default();
        // SAFETY: called once at the top of main, before any thread starts.
        unsafe { std::env::set_var("PATH", format!("{}:{path}", bin.display())) };
    }
}

/// One OpenShell core commit for every part, so a fresh clone installs the same bits as the last tested run.
/// The CLI and gateway are built from it, the Docker driver from the desktop commit that pins it,
/// and sandboxes run the images tagged with it. Upstream publishes no driver release yet (two-faced-agent-p9q).
const CORE: &str = "https://github.com/ai-openshell/openshell";
const CORE_REV: &str = "a1efbb3839b857683b4602704b532e02757537a5";
const DESKTOP: &str = "https://github.com/ai-openshell/desktop";
const DESKTOP_REV: &str = "65be9727811579ca70e6f3801901f4d7e772ff45";

fn build(root: &Path, repo: &str, rev: &str, package: &str, features: &[&str]) {
    let ok = Command::new("cargo")
        .args(["install", "--locked", "--quiet", "--git", repo, "--rev", rev, package])
        .args(features)
        .arg("--root")
        .arg(root)
        .status()
        .is_ok_and(|s| s.success());
    must(ok, &format!("could not build {package}; see the cargo output above"));
}

/// The gateway links libz3; Devbox puts it on `LIBRARY_PATH`.
fn has_z3(library_path: &str) -> bool {
    library_path.split(':').filter(|d| !d.is_empty()).any(|d| ["libz3.dylib", "libz3.so"].iter().any(|f| Path::new(d).join(f).exists()))
}

fn install(h: &Path) {
    must(
        has_z3(&std::env::var("LIBRARY_PATH").unwrap_or_default()),
        "building the gateway needs the Z3 library, which Devbox provides; run: devbox run -- cargo xtask up",
    );
    let root = h.join("build");
    println!("   openshell, openshell-gateway: core {}", &CORE_REV[..9]);
    build(&root, CORE, CORE_REV, "openshell-cli", &[]);
    // Cedar policies exist only behind this flag, as in upstream's dev release.
    build(&root, CORE, CORE_REV, "openshell-gateway", &["--features", "experimental"]);
    println!("   openshell-driver-docker: desktop {}", &DESKTOP_REV[..7]);
    build(&root, DESKTOP, DESKTOP_REV, "openshell-driver-docker", &[]);
    let real = h.join("real");
    for (bin, into) in [("openshell", "bin"), ("openshell-gateway", "bin"), ("openshell-driver-docker", "libexec")] {
        std::fs::create_dir_all(real.join(into)).expect("mkdir");
        std::fs::copy(root.join("bin").join(bin), real.join(into).join(bin)).expect("copy a built binary");
    }
    let wrapper = h.join("bin/openshell");
    std::fs::create_dir_all(h.join("bin")).expect("mkdir");
    std::fs::write(
        &wrapper,
        "#!/bin/sh\n# The lab's OpenShell CLI, with its gateway registration kept in this clone.\nh=\"$(cd \"$(dirname \"$0\")/..\" && pwd)\"\nexport XDG_CONFIG_HOME=\"$h/config\" OPENSHELL_LOCAL_TLS_DIR=\"$h/tls\"\nexec \"$h/real/bin/openshell\" \"$@\"\n",
    )
    .expect("write wrapper");
    must(quiet(&["chmod", "+x", &wrapper.to_string_lossy()]), "chmod failed");
}

fn running(h: &Path) -> bool {
    quiet(&["pgrep", "-f", &h.join("real/bin/openshell-gateway").to_string_lossy()])
}

pub fn up() -> i32 {
    let root = std::env::current_dir().expect("cwd");
    let h = home();
    let wrapper = h.join("bin/openshell");
    let w = wrapper.to_string_lossy().into_owned();
    if !wrapper.exists() {
        println!("== build OpenShell at core {} into {} (several minutes, once)", &CORE_REV[..9], h.display());
        install(&h);
    }
    println!("== {}", capture(&[&w, "--version"]).trim());
    let gateway = h.join("real/bin/openshell-gateway");
    let tls = h.join("tls");
    let state = state_dir(&root);
    let env = [
        ("XDG_CONFIG_HOME", h.join("config").to_string_lossy().into_owned()),
        ("XDG_DATA_HOME", h.join("data").to_string_lossy().into_owned()),
        ("XDG_STATE_HOME", state.clone()),
        ("OPENSHELL_LOCAL_TLS_DIR", tls.to_string_lossy().into_owned()),
        ("OPENSHELL_SANDBOX_RUNTIME_IMAGE", format!("quay.io/ai-openshell/sandbox:{CORE_REV}")),
        ("OPENSHELL_SUPERVISOR_IMAGE", format!("quay.io/ai-openshell/supervisor:{CORE_REV}")),
    ];
    for d in ["config", "data"] {
        std::fs::create_dir_all(h.join(d)).expect("mkdir");
    }
    std::fs::create_dir_all(&state).expect("mkdir state");
    if !tls.join("ca.crt").exists() {
        let ok = Command::new(&gateway)
            .args(["generate-certs", "--output-dir", &tls.to_string_lossy(), "--server-san", "host.openshell.internal"])
            .envs(env.iter().cloned())
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        must(ok, "generate-certs failed");
    }
    let config = h.join("gateway.toml");
    let t = |p: &str| tls.join(p).to_string_lossy().into_owned();
    std::fs::write(
        &config,
        format!(
            "[openshell]\nversion = 2\n\n[openshell.gateway]\ncompute_driver = \"docker\"\nserver_sans = [\"host.openshell.internal\", \"localhost\"]\n\n\
             [openshell.gateway.tls]\ncert_path = \"{}\"\nkey_path = \"{}\"\nclient_ca_path = \"{}\"\n\n\
             [openshell.gateway.gateway_jwt]\nsigning_key_path = \"{}\"\npublic_key_path = \"{}\"\nkid_path = \"{}\"\n\n\
             [openshell.drivers.docker]\nsocket_path = \"/var/run/docker.sock\"\nsandbox_label = \"two-faced-agent\"\n",
            t("server/tls.crt"), t("server/tls.key"), t("ca.crt"), t("jwt/signing.pem"), t("jwt/public.pem"), t("jwt/kid")
        ),
    )
    .expect("write gateway.toml");
    if running(&h) {
        println!("== the gateway is already running");
    } else {
        must(quiet(&["docker", "version"]), "docker is not reachable");
        must(!quiet(&["sh", "-c", "lsof -nP -iTCP:17670 -sTCP:LISTEN"]), "port 17670 is taken; stop the other OpenShell gateway first");
        println!("== start the gateway (log: {})", h.join("gateway.log").display());
        let log = std::fs::File::create(h.join("gateway.log")).expect("log");
        // Never waited on: the gateway outlives this command, and `down` stops it.
        #[allow(clippy::zombie_processes)]
        Command::new("nohup")
            .arg(&gateway)
            .args(["--config", &config.to_string_lossy()])
            .envs(env.iter().cloned())
            .stdin(Stdio::null())
            .stdout(log.try_clone().expect("log"))
            .stderr(log)
            .spawn()
            .expect("start gateway");
    }
    if !capture(&[&w, "gateway", "list"]).contains(NAME) {
        must(wait_until(|| quiet(&[&w, "gateway", "add", ENDPOINT, "--local", "--name", NAME]), 15), "could not register the gateway; see .tools/openshell/gateway.log");
    }
    must(wait_until(|| quiet(&[&w, "status"]), 15), "the gateway does not answer; see .tools/openshell/gateway.log");
    println!("== ready: {ENDPOINT}, registered as {NAME}. `cargo xtask down` stops it.");
    0
}

pub fn down() -> i32 {
    let h = home();
    if running(&h) {
        let _ = quiet(&["pkill", "-f", &h.join("real/bin/openshell-gateway").to_string_lossy()]);
        println!("stopped the gateway; sandboxes and state are kept for the next `cargo xtask up`");
    } else {
        println!("no lab gateway is running");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z3_is_found_only_where_it_is() {
        let d = std::env::temp_dir().join(format!("z3-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let dir = d.to_string_lossy().into_owned();
        assert!(!has_z3(""));
        assert!(!has_z3(&dir));
        std::fs::write(d.join("libz3.dylib"), "").unwrap();
        assert!(has_z3(&format!("/nowhere:{dir}")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn state_dir_stays_short() {
        assert!(state_dir(Path::new("/r")).ends_with("/r/.scratch/os"));
        assert!(state_dir(Path::new(&("/".to_string() + &"d".repeat(60)))).ends_with("/.cache/two-faced-agent/os"));
    }
}
