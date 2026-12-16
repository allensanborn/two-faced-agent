//! cargo xtask up | down
//!
//! One local OpenShell development gateway for every lab, kept inside the clone.
//! `up` downloads the rolling `dev` release (CLI, gateway) into the git-ignored
//! `.tools/openshell/real`, checks each archive against the release's own
//! checksum file, builds the Docker driver from source when the release lacks it, makes TLS material, starts the gateway in the
//! background and registers it. `.tools/openshell/bin/openshell` is a wrapper
//! that keeps the CLI's registration in `.tools/openshell/config`, so nothing
//! under `~/.config` changes. Every xtask command puts that wrapper first on
//! PATH, and so does `devbox shell`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{capture, must, quiet, wait_until};

const RELEASE: &str = "https://github.com/NVIDIA/openshell/releases/download/dev";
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

/// Release asset names for this host: (CLI triple, gateway and driver triple).
fn triples(os: &str, arch: &str) -> Option<(String, String)> {
    let arch = match arch { "arm64" | "aarch64" => "aarch64", "x86_64" => "x86_64", _ => return None };
    match os {
        "Darwin" => Some((format!("{arch}-apple-darwin"), format!("{arch}-apple-darwin"))),
        "Linux" => Some((format!("{arch}-unknown-linux-musl"), format!("{arch}-unknown-linux-gnu"))),
        _ => None,
    }
}

fn sha256(file: &Path) -> String {
    capture(&["shasum", "-a", "256", &file.to_string_lossy()]).split_whitespace().next().unwrap_or("").to_string()
}

fn install(h: &Path) {
    let (cli, gw) = triples(capture(&["uname", "-s"]).trim(), capture(&["uname", "-m"]).trim()).unwrap_or_else(|| {
        eprintln!("error: no OpenShell dev build for this host");
        std::process::exit(1)
    });
    let dl = h.join("dl");
    std::fs::create_dir_all(&dl).expect("mkdir");
    let mut sums = String::new();
    for f in ["openshell-checksums-sha256.txt", "openshell-gateway-checksums-sha256.txt"] {
        let p = dl.join(f);
        must(quiet(&["curl", "-fsSL", "-o", &p.to_string_lossy(), &format!("{RELEASE}/{f}")]), &format!("download failed: {f}"));
        sums += &std::fs::read_to_string(p).unwrap_or_default();
    }
    let real = h.join("real");
    for (asset, into) in [
        (format!("openshell-{cli}.tar.gz"), "bin"),
        (format!("openshell-gateway-{gw}.tar.gz"), "bin"),
        (format!("openshell-driver-docker-{gw}.tar.gz"), "libexec"),
    ] {
        let want = sums.lines().find(|l| l.ends_with(&format!("  {asset}"))).and_then(|l| l.split_whitespace().next()).unwrap_or("");
        if want.is_empty() && asset.starts_with("openshell-driver-docker") {
            build_driver(h, &real.join(into));
            continue;
        }
        must(!want.is_empty(), &format!("{asset} is not in the dev release's checksum files"));
        let p = dl.join(&asset);
        println!("   {asset}");
        must(quiet(&["curl", "-fsSL", "-o", &p.to_string_lossy(), &format!("{RELEASE}/{asset}")]), &format!("download failed: {asset}"));
        must(sha256(&p) == want, &format!("{asset} does not match the release checksum"));
        std::fs::create_dir_all(real.join(into)).expect("mkdir");
        must(quiet(&["tar", "-xzf", &p.to_string_lossy(), "-C", &real.join(into).to_string_lossy()]), &format!("unpack failed: {asset}"));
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

/// Upstream moved the compute drivers out of the core release on 2026-12-10 (commit b1c0ad5),
/// and their new home publishes no builds, so the driver is built from source.
/// This desktop commit pins OpenShell core at a1efbb383, the commit the dev release was built from on 2026-12-16.
/// shortcut: the dev release keeps moving, so this pin can fall behind it; bump it when sandboxes stop starting.
const DESKTOP: &str = "https://github.com/ai-openshell/desktop";
const DESKTOP_REV: &str = "65be9727811579ca70e6f3801901f4d7e772ff45";

fn build_driver(h: &Path, into: &Path) {
    println!("   openshell-driver-docker: not in the dev release; building it from {DESKTOP} (a few minutes, once)");
    let root = h.join("build");
    let ok = Command::new("cargo")
        .args(["install", "--locked", "--quiet", "--git", DESKTOP, "--rev", DESKTOP_REV, "openshell-driver-docker", "--root"])
        .arg(&root)
        .status()
        .is_ok_and(|s| s.success());
    must(ok, "could not build the Docker driver; see the cargo output above");
    std::fs::create_dir_all(into).expect("mkdir");
    std::fs::copy(root.join("bin/openshell-driver-docker"), into.join("openshell-driver-docker")).expect("copy the driver");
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
        println!("== download the OpenShell dev build into {}", h.display());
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
    fn assets_follow_the_host() {
        assert_eq!(triples("Darwin", "arm64"), Some(("aarch64-apple-darwin".into(), "aarch64-apple-darwin".into())));
        assert_eq!(triples("Linux", "x86_64"), Some(("x86_64-unknown-linux-musl".into(), "x86_64-unknown-linux-gnu".into())));
        assert_eq!(triples("Windows_NT", "x86_64"), None);
    }

    #[test]
    fn state_dir_stays_short() {
        assert!(state_dir(Path::new("/r")).ends_with("/r/.scratch/os"));
        assert!(state_dir(Path::new(&("/".to_string() + &"d".repeat(60)))).ends_with("/.cache/two-faced-agent/os"));
    }
}
