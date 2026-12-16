//! cargo xtask tutorial <slug> [--solve] [--input TASK=VALUE]...
//!
//! Runs an iximiuz Labs-style tutorial (`tutorials/<slug>/index.md`) on this
//! machine. The tasks in its front matter are the only copy of each check, so
//! the same scripts serve a learner here and a playground on iximiuz Labs.
//!
//! The runner follows the platform's task engine:
//! - `init` tasks run first, in `needs` order.
//! - A regular task becomes active once its `needs` (and every init task) completed.
//! - About once a second each active task runs `failcheck`, then `run`, then,
//!   after a failed `run`, `hintcheck`. A task is edge-activated: once it has
//!   completed or failed it never runs again.
//! - `x(.input)` is the learner's answer to a `::user-input-task`, and
//!   `x(.needs.T.stdout)` is the output of completed task `T`.
//! - `playground.startupFiles` are created before the first task runs.
//!
//! Without `--solve` the learner works in another terminal and the runner shows
//! each task as it activates, completes, hints or fails. With `--solve` it runs
//! the tutorial's `.solution.sh` first and takes inputs from `.solution-inputs`
//! (`TASK=VALUE` lines), from a `.solution-inputs` the script wrote in the
//! learner's home, or `--input`, which makes the tutorial an unattended demo.
//!
//! shortcut: every machine is this one, and VM paths map under
//! `.scratch/tutorials/<slug>/root`. Scripts name the learner's home as
//! `/home/laborant` (tasks run as root on the platform, so `$HOME` is not it),
//! and the runner rewrites that path to the mapped directory. `HOME` itself is
//! left alone, because tools such as mise shims read their state from it.
//! `user`, `machine` and `helper` tasks are ignored; add them when a tutorial needs them.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;

const DEFAULT_TIMEOUT: u64 = 10;
const LAB_HOME: &str = "/home/laborant";

#[derive(Deserialize, Default)]
pub struct FrontMatter {
    pub title: String,
    #[serde(default)]
    pub playground: Playground,
    #[serde(default)]
    pub tasks: BTreeMap<String, Task>,
}

#[derive(Deserialize, Default)]
pub struct Playground {
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "startupFiles")]
    pub startup_files: Vec<StartupFile>,
    #[serde(default)]
    pub machines: Vec<Machine>,
}

#[derive(Deserialize, Default)]
pub struct Machine {
    #[serde(default, rename = "startupFiles")]
    pub startup_files: Vec<StartupFile>,
}

#[derive(Deserialize, Clone)]
pub struct StartupFile {
    pub path: String,
    pub content: Option<String>,
    /// `__static__/<path>`: a file or a whole directory from the tutorial.
    pub source: Option<String>,
    #[serde(default)]
    pub append: bool,
}

#[derive(Deserialize, Clone, Default)]
pub struct Task {
    #[serde(default)]
    pub init: bool,
    #[serde(default)]
    pub helper: bool,
    pub run: String,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub env: Vec<String>,
    pub timeout_seconds: Option<u64>,
    pub hintcheck: Option<String>,
    pub failcheck: Option<String>,
}

/// A `::simple-task` or `::user-input-task` from the markdown body.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    pub name: String,
    pub input: bool,
    pub validate: Option<String>,
    pub destination: Option<String>,
    pub active: String,
    pub completed: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Waiting,
    Active,
    Completed(String),
    Failed(String),
}

/// Splits `index.md` into its YAML front matter and markdown body.
pub fn split(doc: &str) -> Result<(&str, &str), String> {
    let rest = doc.strip_prefix("---\n").ok_or("index.md must start with a --- front matter line")?;
    let end = rest.find("\n---\n").ok_or("no closing --- for the front matter")?;
    Ok((&rest[..end], &rest[end + 5..]))
}

/// Reads the task cards from the body, in order of appearance.
pub fn cards(body: &str) -> Vec<Card> {
    let mut out = Vec::new();
    let mut lines = body.lines().peekable();
    while let Some(line) = lines.next() {
        let kind = line.trim();
        if kind != "::simple-task" && kind != "::user-input-task" {
            continue;
        }
        let mut card = Card { input: kind == "::user-input-task", ..Card::default() };
        let mut section = "";
        for l in lines.by_ref() {
            let t = l.trim();
            if t == "::" {
                break;
            }
            match t {
                "#active" => section = "active",
                "#completed" => section = "completed",
                "---" => {}
                _ if section.is_empty() => {
                    if let Some((k, v)) = t.split_once(':').and_then(|(_, rest)| rest.split_once(':')) {
                        let v = v.trim().trim_matches('\'').trim_matches('"').to_string();
                        match k {
                            "name" => card.name = v,
                            "validateRegex" => card.validate = Some(v),
                            "destination" => card.destination = Some(v),
                            _ => {}
                        }
                    }
                }
                _ => {
                    let target = if section == "active" { &mut card.active } else { &mut card.completed };
                    if !t.is_empty() {
                        if !target.is_empty() {
                            target.push(' ');
                        }
                        target.push_str(t);
                    }
                }
            }
        }
        out.push(card);
    }
    out
}

/// Replaces `x(.input)` and `x(.needs.T.stdout)` in a script or env value, and
/// maps the learner's home onto this machine.
pub fn substitute(text: &str, input: Option<&str>, outputs: &HashMap<String, String>, home: &Path) -> String {
    let mut s = text.replace("x(.input)", input.unwrap_or("")).replace(LAB_HOME, &home.to_string_lossy());
    for (name, out) in outputs {
        s = s.replace(&format!("x(.needs.{name}.stdout)"), out.trim_end());
    }
    s
}

/// Maps a VM path onto the local root.
pub fn local(root: &Path, vm_path: &str) -> PathBuf {
    root.join(vm_path.trim_start_matches('/'))
}

/// Tasks whose `needs` have all completed, and which are still waiting.
pub fn ready(tasks: &BTreeMap<String, Task>, state: &HashMap<String, State>, init_phase: bool) -> Vec<String> {
    let done = |n: &String| matches!(state.get(n), Some(State::Completed(_)));
    let inits_done = tasks.iter().filter(|(_, t)| t.init).all(|(n, _)| done(n));
    tasks
        .iter()
        .filter(|(n, t)| !t.helper && t.init == init_phase && state.get(*n) == Some(&State::Waiting))
        .filter(|(_, t)| t.needs.iter().all(done) && (init_phase || inits_done))
        .map(|(n, _)| n.clone())
        .collect()
}

struct Outcome {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn sh(script: &str, home: &Path, env: &[(String, String)], timeout: u64) -> Outcome {
    let mut child = match Command::new("bash")
        .args(["-c", script])
        .current_dir(home)
        .envs(env.iter().cloned())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return Outcome { code: None, stdout: String::new(), stderr: e.to_string() },
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > Duration::from_secs(timeout) => {
                let _ = child.kill();
                let _ = child.wait();
                return Outcome { code: None, stdout: String::new(), stderr: format!("timed out after {timeout} s") };
            }
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let out = child.wait_with_output().expect("wait");
    Outcome {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

pub fn run(args: &[&str]) -> i32 {
    let (Some(slug), rest) = (args.first(), &args[args.len().min(1)..]) else {
        eprintln!("usage: cargo xtask tutorial <slug> [--solve] [--input TASK=VALUE]...");
        return 2;
    };
    let mut solve = false;
    let mut inputs: HashMap<String, String> = HashMap::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match *a {
            "--solve" => solve = true,
            "--input" => {
                let Some((k, v)) = it.next().and_then(|kv| kv.split_once('=')) else {
                    eprintln!("--input needs TASK=VALUE");
                    return 2;
                };
                inputs.insert(k.into(), v.into());
            }
            other => {
                eprintln!("unknown argument {other}");
                return 2;
            }
        }
    }
    let dir = PathBuf::from("tutorials").join(slug);
    let doc = match std::fs::read_to_string(dir.join("index.md")) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: {}: {e}", dir.join("index.md").display());
            return 1;
        }
    };
    let (yaml, body) = match split(&doc) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let fm: FrontMatter = match serde_yaml::from_str(yaml) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("error: front matter: {e}");
            return 1;
        }
    };
    let cards = cards(body);
    if let Some(missing) = cards.iter().find(|c| !fm.tasks.contains_key(&c.name)) {
        eprintln!("error: the body names task {} but the front matter doesn't define it", missing.name);
        return 1;
    }
    if solve {
        read_inputs(&dir.join(".solution-inputs"), &mut inputs);
    }

    let root = PathBuf::from(".scratch/tutorials").join(slug).join("root");
    let _ = std::fs::remove_dir_all(&root);
    let home = local(&root, LAB_HOME);
    std::fs::create_dir_all(&home).expect("create home");
    let home = home.canonicalize().expect("home");
    let root = root.canonicalize().expect("root");
    println!("== {}  (playground: {}; local root: {})", fm.title, fm.playground.name, root.display());
    let files: Vec<StartupFile> = fm.playground.startup_files.iter().chain(fm.playground.machines.iter().flat_map(|m| &m.startup_files)).cloned().collect();
    for f in &files {
        if let Err(e) = startup_file(&dir, &root, f) {
            eprintln!("error: startup file {}: {e}", f.path);
            return 1;
        }
    }

    let mut state: HashMap<String, State> = fm.tasks.keys().map(|k| (k.clone(), State::Waiting)).collect();
    let mut outputs: HashMap<String, String> = HashMap::new();

    // Init tasks, each looped until it completes or times out.
    loop {
        let next = ready(&fm.tasks, &state, true);
        if next.is_empty() {
            break;
        }
        for name in next {
            let t = &fm.tasks[&name];
            let deadline = Instant::now() + Duration::from_secs(t.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT));
            let s = loop {
                let o = sh(&substitute(&t.run, None, &outputs, &home), &home, &task_env(t, &outputs, &home), t.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT));
                if o.code == Some(0) {
                    break State::Completed(o.stdout);
                }
                if Instant::now() > deadline {
                    break State::Failed(format!("{}{}", o.stdout, o.stderr));
                }
                std::thread::sleep(Duration::from_secs(1));
            };
            if let State::Failed(why) = &s {
                eprintln!("init task {name} failed:\n{why}");
                return 1;
            }
            if let State::Completed(out) = &s {
                outputs.insert(name.clone(), out.clone());
            }
            println!("  init {name}: done");
            state.insert(name, s);
        }
    }

    if solve {
        let script = dir.join(".solution.sh");
        println!("\n== solving with {}", script.display());
        let text = std::fs::read_to_string(&script).unwrap_or_default();
        let o = sh(&substitute(&text, None, &outputs, &home), &home, &[], 300);
        print!("{}", indent(&o.stdout));
        if o.code != Some(0) {
            eprintln!("the solution script failed:\n{}", o.stderr);
            return 1;
        }
        // An answer only the run can know (a count the model changed) is written here by the script.
        read_inputs(&home.join(".solution-inputs"), &mut inputs);
    }

    // Answers typed by the learner arrive on a channel, so other tasks keep running.
    let (tx, rx) = mpsc::channel::<String>();
    if !solve {
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        // The lab folder is the tutorial's startup directory, or the home when it has none.
        let lab = files.iter().find(|f| f.source.is_some()).map_or(home.clone(), |f| local(&root, &f.path));
        println!("\nWork in another terminal, in the lab folder. Paste this line there:");
        println!("  cd {}", shell_quote(&lab.to_string_lossy()));
        println!("Every command in the tutorial is run from that folder. Ctrl-C here stops the checks.");
        // Chapters that run services get one page that shows all of them.
        if fm.playground.name == "docker" {
            if crate::panes::spawn() {
                println!("\nEverything this chapter shows, on one page: http://{}", crate::panes::ADDR);
            } else {
                println!("\nThe one-page view is not available: something else is using {}. The chapter works without it.", crate::panes::ADDR);
            }
        }
    }
    let order: Vec<String> = cards.iter().map(|c| c.name.clone()).chain(fm.tasks.keys().filter(|k| !cards.iter().any(|c| &c.name == *k)).cloned()).collect();
    let by_name: HashMap<&str, &Card> = cards.iter().map(|c| (c.name.as_str(), c)).collect();
    let mut asking: Option<String> = None;
    let mut last_hint: HashMap<String, String> = HashMap::new();
    let started = Instant::now();
    loop {
        for name in ready(&fm.tasks, &state, false) {
            state.insert(name.clone(), State::Active);
            let text = by_name.get(name.as_str()).map_or(name.as_str(), |c| c.active.as_str());
            println!("\n  [ ] {text}");
        }
        for name in &order {
            if state.get(name) != Some(&State::Active) || fm.tasks[name].init || fm.tasks[name].helper {
                continue;
            }
            let t = &fm.tasks[name];
            let card = by_name.get(name.as_str());
            if card.is_some_and(|c| c.input) && !inputs.contains_key(name) {
                if solve {
                    eprintln!("error: no input for {name}: add it to .solution-inputs or pass --input {name}=VALUE");
                    return 1;
                }
                if asking.is_none() {
                    println!("      Type your answer for this task and press Enter:");
                    asking = Some(name.clone());
                }
                // Only the task that asked may take a typed answer; another active input task would drop it.
                if asking.as_deref() != Some(name.as_str()) {
                    continue;
                }
                match rx.try_recv() {
                    Ok(answer) => {
                        let valid = card.and_then(|c| c.validate.as_ref()).is_none_or(|re| regex::Regex::new(re).is_ok_and(|r| r.is_match(&answer)));
                        if !valid {
                            println!("      That answer doesn't have the expected form. Try again:");
                            continue;
                        }
                        if let Some(dest) = card.and_then(|c| c.destination.as_ref()) {
                            let p = local(&root, dest);
                            let _ = std::fs::create_dir_all(p.parent().unwrap());
                            let _ = std::fs::write(p, &answer);
                        }
                        inputs.insert(name.clone(), answer);
                        asking = None;
                    }
                    _ => continue,
                }
            }
            let input = inputs.get(name).map(String::as_str);
            let env = task_env(t, &outputs, &home);
            let timeout = t.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT);
            if let Some(fc) = &t.failcheck {
                let o = sh(&substitute(fc, input, &outputs, &home), &home, &env, timeout);
                if o.code != Some(0) {
                    println!("  [x] {}", first_lines(&o.stdout, &o.stderr));
                    state.insert(name.clone(), State::Failed(o.stdout));
                    continue;
                }
            }
            let o = sh(&substitute(&t.run, input, &outputs, &home), &home, &env, timeout);
            if o.code == Some(0) {
                let text = card.map_or(name.as_str(), |c| c.completed.as_str());
                println!("  [v] {text}");
                outputs.insert(name.clone(), o.stdout.clone());
                state.insert(name.clone(), State::Completed(o.stdout));
                continue;
            }
            let hint = t.hintcheck.as_ref().map(|hc| sh(&substitute(hc, input, &outputs, &home), &home, &env, timeout).stdout).unwrap_or_default();
            if solve && started.elapsed() > Duration::from_secs(20) {
                println!("  [x] {name}: {}", first_lines(&hint, &format!("{}{}", o.stdout, o.stderr)));
                state.insert(name.clone(), State::Failed(o.stdout));
                continue;
            }
            if !hint.trim().is_empty() && last_hint.get(name) != Some(&hint) {
                println!("      Hint: {}", hint.trim().replace('\n', "\n            "));
                last_hint.insert(name.clone(), hint);
            }
            // A wrong answer is dropped, so the learner can submit another, as on the platform.
            if !solve && card.is_some_and(|c| c.input) {
                inputs.remove(name);
                last_hint.remove(name);
            }
        }
        let regular: Vec<&String> = fm.tasks.iter().filter(|(_, t)| !t.init && !t.helper).map(|(n, _)| n).collect();
        let finished = regular.iter().all(|n| matches!(state.get(*n), Some(State::Completed(_) | State::Failed(_))));
        // Tasks still waiting on a failed task can never activate.
        let stuck = !regular.iter().any(|n| state.get(*n) == Some(&State::Active)) && ready(&fm.tasks, &state, false).is_empty();
        if finished || stuck {
            let done = regular.iter().filter(|n| matches!(state.get(**n), Some(State::Completed(_)))).count();
            println!("\n{}: {done} of {} tasks completed.", fm.title, regular.len());
            return i32::from(done != regular.len());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Merges `TASK=VALUE` lines into the answers; an answer already given wins.
fn read_inputs(path: &Path, inputs: &mut HashMap<String, String>) {
    for l in std::fs::read_to_string(path).unwrap_or_default().lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        if let Some((k, v)) = l.split_once('=') {
            inputs.entry(k.trim().into()).or_insert_with(|| v.trim().into());
        }
    }
}

fn task_env(t: &Task, outputs: &HashMap<String, String>, home: &Path) -> Vec<(String, String)> {
    t.env.iter().filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), substitute(v, None, outputs, home))).collect()
}

fn startup_file(dir: &Path, root: &Path, f: &StartupFile) -> Result<(), String> {
    let dest = local(root, &f.path);
    std::fs::create_dir_all(dest.parent().ok_or("no parent")?).map_err(|e| e.to_string())?;
    if let Some(src) = &f.source {
        let src = dir.join(src);
        let ok = Command::new("cp").arg("-R").arg(&src).arg(&dest).status().map_err(|e| e.to_string())?.success();
        return if ok { Ok(()) } else { Err(format!("cp {} failed", src.display())) };
    }
    let content = f.content.clone().unwrap_or_default();
    if f.append {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&dest).map_err(|e| e.to_string())?;
        file.write_all(content.as_bytes()).map_err(|e| e.to_string())
    } else {
        std::fs::write(&dest, content).map_err(|e| e.to_string())
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn indent(s: &str) -> String {
    s.lines().map(|l| format!("  {l}\n")).collect()
}

fn first_lines(out: &str, err: &str) -> String {
    let text = if out.trim().is_empty() { err } else { out };
    text.trim().lines().take(3).collect::<Vec<_>>().join(" / ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "---\ntitle: T\ntasks:\n  init_a:\n    init: true\n    run: 'true'\n  verify_b:\n    needs: [verify_c]\n    run: 'true'\n  verify_c:\n    run: 'true'\n---\n\nText.\n\n::simple-task\n---\n:tasks: tasks\n:name: verify_c\n---\n#active\nDo C.\n#completed\nC is done.\n::\n\n::user-input-task\n---\n:tasks: tasks\n:name: verify_b\n:validateRegex: ^(allow|deny)$\n:destination: /tmp/b.txt\n---\n#active\nWhat verdict\ndid you get?\n#completed\nRight.\n::\n";

    #[test]
    fn splits_front_matter_and_reads_cards() {
        let (yaml, body) = split(DOC).unwrap();
        let fm: FrontMatter = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(fm.tasks.len(), 3);
        let c = cards(body);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0], Card { name: "verify_c".into(), active: "Do C.".into(), completed: "C is done.".into(), ..Card::default() });
        assert!(c[1].input);
        assert_eq!(c[1].validate.as_deref(), Some("^(allow|deny)$"));
        assert_eq!(c[1].destination.as_deref(), Some("/tmp/b.txt"));
        assert_eq!(c[1].active, "What verdict did you get?");
    }

    #[test]
    fn init_tasks_gate_regular_tasks_and_needs_order_them() {
        let (yaml, _) = split(DOC).unwrap();
        let fm: FrontMatter = serde_yaml::from_str(yaml).unwrap();
        let mut state: HashMap<String, State> = fm.tasks.keys().map(|k| (k.clone(), State::Waiting)).collect();
        assert_eq!(ready(&fm.tasks, &state, true), vec!["init_a"]);
        assert!(ready(&fm.tasks, &state, false).is_empty(), "regular tasks wait for init tasks");
        state.insert("init_a".into(), State::Completed(String::new()));
        assert_eq!(ready(&fm.tasks, &state, false), vec!["verify_c"]);
        state.insert("verify_c".into(), State::Completed(String::new()));
        assert_eq!(ready(&fm.tasks, &state, false), vec!["verify_b"]);
    }

    #[test]
    fn substitutes_input_and_needs_output() {
        let outputs = HashMap::from([("verify_c".to_string(), "loki\n".to_string())]);
        assert_eq!(substitute("[x(.input)] x(.needs.verify_c.stdout)", Some("deny"), &outputs, Path::new("/h")), "[deny] loki");
        assert_eq!(substitute("cd /home/laborant/lab4", None, &outputs, Path::new("/r/h")), "cd /r/h/lab4");
    }

    #[test]
    fn vm_paths_map_under_the_local_root() {
        assert_eq!(local(Path::new("/r"), "/home/laborant/lab"), PathBuf::from("/r/home/laborant/lab"));
    }

    #[test]
    fn scripts_report_exit_code_and_time_out() {
        let home = Path::new(".");
        let o = sh("echo hi; exit 3", home, &[], 5);
        assert_eq!((o.code, o.stdout.as_str()), (Some(3), "hi\n"));
        assert_eq!(sh("sleep 5", home, &[], 1).code, None, "a task past its timeout is killed");
    }
}
