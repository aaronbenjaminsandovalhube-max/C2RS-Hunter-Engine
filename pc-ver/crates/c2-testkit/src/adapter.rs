//! What each runner starts for a test ([`plan`]) and what its ending and
//! output say ([`judge`]). An adapter does not run anything itself: the
//! session runner (`run`) does, the same way for all of them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::catalog::{placeholders, Adapter, Test};
use crate::config::DataKey;
use crate::platform::Platform;
use crate::run::process::Spec;

mod c_tests;
pub mod capture;
pub mod headless;
mod judge;

use headless::Headless;
pub use judge::{judge, Judgement, StepEnd};

/// What the runner knows when it plans a test.
#[derive(Debug)]
pub struct Context {
    pub repo: PathBuf,
    /// The folder `{run}` names: what the test leaves behind.
    pub out: PathBuf,
    /// The folder `{work}` names, removed after the run.
    pub work: PathBuf,
    pub games: BTreeMap<String, PathBuf>,
    pub data: BTreeMap<DataKey, Vec<PathBuf>>,
    /// The `{run}` folder of each test this one needs.
    pub deps: BTreeMap<String, PathBuf>,
    pub python: Option<PathBuf>,
    /// Cargo's target folder for the PC workspace, when configured.
    pub build_dir: Option<PathBuf>,
    /// Variables of this process the command must not inherit.
    pub unset: Vec<String>,
    /// The platform the result is for.
    pub platform: Platform,
    /// The release binaries (`{bin}`).
    pub bin: PathBuf,
    /// Where the session keeps the folders its tests share (`{shared:ID}`).
    pub shared: PathBuf,
    pub repeat: u32,
    pub size: String,
    /// The run the configuration compares this test with.
    pub baseline: Option<String>,
    /// The configuration's variables for this platform.
    pub env: BTreeMap<String, String>,
    /// The session the original engine runs in; `None` on the desktop.
    pub headless: Option<Headless>,
    /// Where this user's Python packages are, for a private home.
    pub python_user_base: Option<PathBuf>,
}

/// One command of a test.
#[derive(Debug)]
pub struct Step {
    pub name: String,
    pub spec: Spec,
    /// Run only if the step before it exited with 0.
    pub needs_previous: bool,
    /// Where the command's real ending is written, when what is started only
    /// surrounds it.
    pub status: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoPlan {
    /// This build of `c2test` cannot run such a test.
    Unsupported(String),
    /// It cannot be started as the catalog describes it.
    Broken(String),
}

impl Context {
    fn value(&self, name: &str) -> Option<String> {
        let path = |p: &Path| p.to_string_lossy().into_owned();
        Some(match name.split_once(':') {
            None => match name {
                "repo" => path(&self.repo),
                "run" => path(&self.out),
                "work" => path(&self.work),
                "bin" => path(&self.bin),
                "repeat" => self.repeat.to_string(),
                "size" => self.size.clone(),
                _ => return None,
            },
            Some(("game", id)) => path(self.games.get(id)?),
            Some(("dep", id)) => path(self.deps.get(id)?),
            Some(("shared", id)) if self.games.contains_key(id) => path(&self.shared.join(id)),
            Some(("data", key)) => {
                let (_, paths) = self.data.iter().find(|(k, _)| k.key() == key)?;
                // A list is written as the system writes a search path.
                std::env::join_paths(paths)
                    .ok()?
                    .to_string_lossy()
                    .into_owned()
            }
            Some(_) => return None,
        })
    }

    /// `text` with each `{...}` replaced, once.
    pub fn expand(&self, text: &str) -> Result<String, NoPlan> {
        let names = placeholders(text).map_err(NoPlan::Broken)?;
        let mut out = String::new();
        let mut rest = text;
        for name in names {
            let token = format!("{{{name}}}");
            let (before, after) = rest
                .split_once(&token)
                .ok_or_else(|| NoPlan::Broken(format!("cannot expand {text:?}")))?;
            let value = self
                .value(name)
                .ok_or_else(|| NoPlan::Broken(format!("{token} has no value")))?;
            out.push_str(before);
            out.push_str(&value);
            rest = after;
        }
        out.push_str(rest);
        Ok(out)
    }

    /// The folder a test runs in.
    fn dir(&self, t: &Test) -> PathBuf {
        t.run
            .dir
            .as_ref()
            .map_or_else(|| self.repo.clone(), |d| self.repo.join(d))
    }

    /// A command of `t`, with the test's own variables.
    fn spec(&self, t: &Test, program: PathBuf, args: Vec<String>) -> Result<Spec, NoPlan> {
        let mut env = self.env.clone();
        if program == Path::new("cargo") {
            // Its output is read, so it must not be coloured.
            env.insert("CARGO_TERM_COLOR".to_string(), "never".to_string());
            let pc = t.run.dir.as_deref() == Some("pc-ver");
            if let Some(dir) = self.build_dir.as_ref().filter(|_| pc) {
                env.insert(
                    "CARGO_TARGET_DIR".to_string(),
                    dir.to_string_lossy().into_owned(),
                );
            }
        }
        for (name, value) in &t.run.env {
            env.insert(name.clone(), self.expand(value)?);
        }
        Ok(Spec {
            program,
            args,
            dir: self.dir(t),
            env,
            unset: self.unset.clone(),
        })
    }

    fn args(&self, t: &Test) -> Result<Vec<String>, NoPlan> {
        t.run.args.iter().map(|a| self.expand(a)).collect()
    }
}

/// The commands that run `t`.
pub fn plan(t: &Test, context: &Context) -> Result<Vec<Step>, NoPlan> {
    let mut steps = commands(t, context)?;
    if context.platform == Platform::OriginalWine {
        if let Some(session) = &context.headless {
            for (i, step) in steps.iter_mut().enumerate() {
                let status = context.work.join(format!("status-{i}"));
                headless::wrap(step, session, context, status);
            }
        }
    }
    Ok(steps)
}

fn commands(t: &Test, context: &Context) -> Result<Vec<Step>, NoPlan> {
    let one = |program: PathBuf, args: Vec<String>| -> Result<Vec<Step>, NoPlan> {
        Ok(vec![Step {
            name: t.id.clone(),
            spec: context.spec(t, program, args)?,
            needs_previous: false,
            status: None,
        }])
    };
    let python = || {
        context
            .python
            .clone()
            .ok_or_else(|| NoPlan::Broken("no Python".into()))
    };
    // The arguments, with the configured run to compare with.
    let compared = || -> Result<Vec<String>, NoPlan> {
        let mut args = context.args(t)?;
        if let Some(baseline) = &context.baseline {
            args.extend(["--baseline".into(), baseline.clone()]);
        }
        Ok(args)
    };
    let unsupported = |why: &str| Err(NoPlan::Unsupported(why.to_string()));
    match t.adapter {
        Adapter::Cargo | Adapter::Parity | Adapter::Cooker => one("cargo".into(), context.args(t)?),
        Adapter::PythonUnittest | Adapter::RealData => one(python()?, context.args(t)?),
        Adapter::CTests => c_tests::plan(t, context),
        Adapter::Command => {
            let mut args = context.args(t)?;
            if args.is_empty() {
                return Err(NoPlan::Broken("a command with no program".into()));
            }
            let program = args.remove(0);
            // A path is one of the checkout's scripts; a bare name is on PATH.
            let program = if program.contains('/') {
                context.repo.join(program)
            } else {
                program.into()
            };
            one(program, args)
        }
        Adapter::Regress => one(context.bin.join("c2-regress"), compared()?),
        Adapter::MenuParity => one(context.bin.join("c2-regress"), context.args(t)?),
        // The original's captures replay ours and are compared as they go.
        Adapter::TextureReview if context.platform == Platform::OriginalWine => {
            one(python()?, context.args(t)?)
        }
        Adapter::TextureReview => one(context.bin.join("c2-pc"), compared()?),
        Adapter::SceneReview => unsupported(
            "c2test has no runner for scene reviews: use tools/scene-review-original.py",
        ),
        Adapter::Azahar | Adapter::Cemu => unsupported("c2test has no emulator runner yet"),
        Adapter::Manual => unsupported("a person runs it"),
    }
}

#[cfg(test)]
#[path = "adapter_tests.rs"]
mod tests;
