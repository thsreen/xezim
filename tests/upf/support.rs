//! Shared by the UPF tests: a scratch directory and a run with a time limit.
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Supplies and one switchable domain `PD` on instance `u_d` of `dut`.
pub const ONE_DOMAIN: &str = "upf_version 3.0
set_design_top dut
create_supply_port VDD
create_supply_port VSS
create_supply_net VDD
create_supply_net VSS
connect_supply_net VDD -ports VDD
connect_supply_net VSS -ports VSS
create_power_domain PD -elements {u_d}
set_domain_supply_net PD -primary_power_net VDD -primary_ground_net VSS
";

/// How long a run that is not about speed may take before it counts as hung.
pub const HANG: Duration = Duration::from_secs(120);

pub struct Run {
    pub out: String,
    pub err: String,
    pub ok: bool,
}

impl Run {
    /// The output lines that start with `R:`, without it.
    pub fn results(&self) -> Vec<&str> {
        self.out
            .lines()
            .filter_map(|l| l.strip_prefix("R:"))
            .collect()
    }

    /// The number after `name=` in the `[PROF]` report.
    pub fn count(&self, name: &str) -> u64 {
        let all = format!("{}{}", self.out, self.err);
        let at = all
            .find(&format!("{name}="))
            .unwrap_or_else(|| panic!("no {name} in:\n{all}"));
        let digits: String = all[at + name.len() + 1..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().unwrap()
    }
}

pub struct Case {
    dir: PathBuf,
    args: Vec<String>,
    env: Vec<(String, String)>,
}

impl Case {
    pub fn new(name: &str, source: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xezim_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.sv"), source).unwrap();
        let args = ["--no-cache", "-s", "tb", "t.sv"]
            .map(String::from)
            .to_vec();
        Case {
            dir,
            args,
            env: Vec::new(),
        }
    }

    pub fn upf(self, intent: &str) -> Self {
        self.file("t.upf", intent).args(&["--upf", "t.upf"])
    }

    pub fn file(self, name: &str, text: &str) -> Self {
        let path = self.dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        self
    }

    pub fn args(mut self, args: &[&str]) -> Self {
        self.args.extend(args.iter().map(|a| a.to_string()));
        self
    }

    pub fn env(mut self, name: &str, value: &str) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    /// Run it, and stop it and fail once it has taken `limit`.
    pub fn run_within(self, limit: Duration) -> Run {
        let mut child = Command::new(env!("CARGO_BIN_EXE_xezim"))
            .current_dir(&self.dir)
            .args(&self.args)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let reader = |mut pipe: Box<dyn Read + Send>| {
            std::thread::spawn(move || {
                let mut text = Vec::new();
                pipe.read_to_end(&mut text).ok();
                String::from_utf8_lossy(&text).into_owned()
            })
        };
        let out = reader(Box::new(child.stdout.take().unwrap()));
        let err = reader(Box::new(child.stderr.take().unwrap()));
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if start.elapsed() >= limit {
                child.kill().ok();
                child.wait().ok();
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let (out, err) = (out.join().unwrap(), err.join().unwrap());
        let Some(status) = status else {
            panic!("the run was stopped: not done after {limit:?}\nstdout:\n{out}\nstderr:\n{err}");
        };
        std::fs::remove_dir_all(&self.dir).ok();
        Run {
            out,
            err,
            ok: status.success(),
        }
    }

    pub fn run(self) -> Run {
        self.run_within(HANG)
    }
}
