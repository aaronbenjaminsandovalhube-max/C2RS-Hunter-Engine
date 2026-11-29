//! One entry per game section of each scenario file, so a scenario's games,
//! and whether they run, are written down once (in the scenario). Which
//! games the original engine also runs is declared in the catalog
//! (`[original]`).

use std::collections::BTreeMap;
use std::path::Path;

use c2_regress::scenario_file::{GameDef, GameStatus, ScenarioFile};

use super::{toml_files, Adapter, Category, Requires, Run, Test, Tool};
use crate::platform::Platform;
use crate::Error;

/// The scenario folder, from the repository root.
pub const DIR: &str = "pc-ver/crates/c2-regress/scenarios";

const TIMEOUT: u32 = 1800;

fn entry(scenario: &ScenarioFile, file: &str, game: &GameDef, original: bool) -> Test {
    let id = scenario.id();
    let mut args: Vec<String> = [
        "run",
        "--scenario",
        &format!("{{repo}}/{DIR}/{file}"),
        "--game-id",
        &game.id,
        "--out",
        "{run}",
        "--label",
        "c2test",
        "--repeat",
        "{repeat}",
    ]
    .map(String::from)
    .to_vec();
    let mut needs = Vec::new();
    let mut requires = Requires::default();
    let (mut planned, mut unsupported) = (None, None);
    match game.status {
        GameStatus::Supported => {
            args.extend(["--game".into(), format!("{{game:{}}}", game.id)]);
            requires.games = vec![game.id.clone()];
            requires.tools = vec![Tool::Cargo];
            needs.push("build/engines".to_string());
            if original {
                needs.push("build/original-hook".to_string());
                args.extend(
                    [
                        "--engine",
                        "original",
                        "--hook-dir",
                        "{dep:build/original-hook}",
                        "--work",
                        &format!("{{shared:{}}}", game.id),
                    ]
                    .map(String::from),
                );
                requires
                    .tools
                    .extend([Tool::Wine, Tool::Clang, Tool::LldLink, Tool::WineHeaders]);
            } else {
                args.extend(["--size", "{size}", "--c2-pc", "{bin}/c2-pc"].map(String::from));
                requires.gpu = true;
            }
        }
        GameStatus::Planned => planned = Some(why(game, "no baseline yet")),
        GameStatus::Unsupported => unsupported = Some(why(game, "the engine cannot load it")),
    }
    let (suffix, engine, platforms) = if original {
        (
            "/original",
            "the original engine",
            vec![Platform::OriginalWine],
        )
    } else {
        (
            "",
            "our engine",
            vec![Platform::PcLinux, Platform::PcWindows],
        )
    };
    Test {
        id: format!("scenario/{id}/{}{suffix}", game.id),
        name: format!("{id}: {}", game.name),
        description: format!(
            "Scenario {id}, version {}, in {engine}.",
            scenario.version()
        ),
        category: Category::Gameplay,
        adapter: Adapter::Regress,
        platforms,
        planned,
        unsupported,
        timeout_seconds: Some(TIMEOUT),
        needs,
        outputs: Vec::new(),
        run: Run {
            args,
            ..Run::default()
        },
        requires,
    }
}

fn why(game: &GameDef, otherwise: &str) -> String {
    if game.reason.is_empty() {
        otherwise.to_string()
    } else {
        game.reason.clone()
    }
}

/// The entries of every scenario file under `repo`. `original` must name
/// games those files support.
pub fn tests(repo: &Path, original: &BTreeMap<String, Vec<String>>) -> Result<Vec<Test>, Error> {
    let mut paths = toml_files(&repo.join(DIR))?;
    paths.sort();
    let mut out = Vec::new();
    let mut unused: BTreeMap<&str, Vec<&str>> = original
        .iter()
        .map(|(s, g)| (s.as_str(), g.iter().map(String::as_str).collect()))
        .collect();
    for path in paths {
        let file = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let scenario = ScenarioFile::load(&path).map_err(|e| Error::Parse {
            file: file.clone(),
            message: format!("{e:#}"),
        })?;
        let mut in_original = unused.remove(scenario.id()).unwrap_or_default();
        for game in scenario.games() {
            out.push(entry(&scenario, &file, game, false));
            if let Some(i) = in_original.iter().position(|g| *g == game.id) {
                if game.status != GameStatus::Supported {
                    return Err(Error::invalid(
                        &file,
                        format!(
                            "the original engine is declared for {}, which is not supported",
                            game.id
                        ),
                    ));
                }
                in_original.remove(i);
                out.push(entry(&scenario, &file, game, true));
            }
        }
        if !in_original.is_empty() {
            return Err(Error::invalid(
                &file,
                format!(
                    "original.{} names games it has not: {in_original:?}",
                    scenario.id()
                ),
            ));
        }
    }
    if let Some(name) = unused.keys().next() {
        return Err(Error::invalid(
            "catalog",
            format!("original.{name}: there is no such scenario"),
        ));
    }
    Ok(out)
}
