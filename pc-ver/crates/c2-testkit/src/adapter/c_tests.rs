//! The Wii U app's host C tests: each `*_test.c` of the entry's folder is
//! compiled into the work folder and run, with the further builds its
//! `run.variants` name.

use super::{Context, NoPlan, Step};
use crate::catalog::Test;

const FLAGS: [&str; 4] = ["-std=c11", "-Wall", "-Wextra", "-UNDEBUG"];

pub(super) fn plan(t: &Test, context: &Context) -> Result<Vec<Step>, NoPlan> {
    let dir = context.dir(t);
    let mut sources: Vec<String> = std::fs::read_dir(&dir)
        .map_err(|e| NoPlan::Broken(format!("{}: {e}", dir.display())))?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix("_test.c").map(|s| format!("{s}_test")))
        .collect();
    sources.sort();
    if sources.is_empty() {
        return Err(NoPlan::Broken(format!("no *_test.c in {}", dir.display())));
    }
    // Each build: its name, source and extra flags.
    let mut builds: Vec<(String, String, Vec<String>)> = Vec::new();
    for source in &sources {
        builds.push((source.clone(), source.clone(), Vec::new()));
        for (name, parts) in &t.run.variants {
            if parts.first() == Some(source) {
                builds.push((name.clone(), source.clone(), parts[1..].to_vec()));
            }
        }
    }
    if let Some((name, _)) = t
        .run
        .variants
        .iter()
        .find(|(_, p)| p.first().is_none_or(|s| !sources.contains(s)))
    {
        return Err(NoPlan::Broken(format!("variant {name} names no source")));
    }
    let mut steps = Vec::new();
    for (name, source, flags) in builds {
        let binary = context.work.join(&name).to_string_lossy().into_owned();
        let mut args: Vec<String> = FLAGS.iter().map(ToString::to_string).collect();
        args.extend(flags);
        args.extend([
            format!("{source}.c"),
            "-lm".into(),
            "-o".into(),
            binary.clone(),
        ]);
        steps.push(Step {
            name: format!("compile {name}"),
            spec: context.spec(t, "cc".into(), args)?,
            needs_previous: false,
            status: None,
        });
        steps.push(Step {
            name,
            spec: context.spec(t, binary.into(), Vec::new())?,
            needs_previous: true,
            status: None,
        });
    }
    Ok(steps)
}
