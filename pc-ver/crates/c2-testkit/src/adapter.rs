//! What each runner starts for a test ([`plan`]) and what its ending and
//! output say ([`judge`]). An adapter does not run anything itself: the
//! session runner (`run`) does, the same way for all of them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::catalog::{placeholders, Adapter, Test};
use crate::config::DataKey;
use crate::run::process::Spec;

mod c_tests;
mod judge;

pub use judge::{judge, Judgement, StepEnd};

/// What the runner knows when it plans a test.
#[derive(Debug, Default)]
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
}

/// One command of a test.
#[derive(Debug)]
pub struct Step {
    pub name: String,
    pub spec: Spec,
    /// Run only if the step before it exited with 0.
    pub needs_previous: bool,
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
                _ => return None,
            },
            Some(("game", id)) => path(self.games.get(id)?),
            Some(("dep", id)) => path(self.deps.get(id)?),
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
        let mut env = BTreeMap::new();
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
    let one = |program: PathBuf, args: Vec<String>| -> Result<Vec<Step>, NoPlan> {
        Ok(vec![Step {
            name: t.id.clone(),
            spec: context.spec(t, program, args)?,
            needs_previous: false,
        }])
    };
    let unsupported = |why: &str| Err(NoPlan::Unsupported(why.to_string()));
    match t.adapter {
        Adapter::Cargo | Adapter::Parity | Adapter::Cooker => one("cargo".into(), context.args(t)?),
        Adapter::PythonUnittest | Adapter::RealData => {
            let python = context
                .python
                .clone()
                .ok_or_else(|| NoPlan::Broken("no Python".into()))?;
            one(python, context.args(t)?)
        }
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
        Adapter::Regress | Adapter::TextureReview | Adapter::SceneReview | Adapter::MenuParity => {
            unsupported(
                "c2test has no runner for captures yet: use tools/regression_audit.py or the \
             runner itself (docs/REGRESSION.md)",
            )
        }
        Adapter::Azahar | Adapter::Cemu => unsupported("c2test has no emulator runner yet"),
        Adapter::Manual => unsupported("a person runs it"),
    }
}

#[cfg(test)]
#[path = "adapter_tests.rs"]
mod tests;
