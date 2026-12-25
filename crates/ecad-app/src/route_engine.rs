//! The routing engine chosen in the Options card, remembered for next
//! time in `engine.txt` in the [state folder](crate::paths::state_dir). It's
//! the user's choice, never saved in a drawing.

use ecad_core::disk;
use ecad_core::engine::{self, RouteEngine, BEST};

use crate::paths;

/// The file in the state folder that names the engine chosen.
const CHOSEN_FILE: &str = "engine.txt";

/// The id of the engine chosen last time; Best of all's if none was, or
/// it's no longer known.
pub(crate) fn chosen() -> &'static str {
    let text = paths::state_dir()
        .and_then(|dir| disk::read_to_string(dir.join(CHOSEN_FILE)).ok())
        .unwrap_or_default();
    id_in(&text)
}

/// Remember engine `id` for next time. Not being able to is no matter:
/// next time starts with the default.
pub(crate) fn remember(id: &str) {
    if let Some(dir) = paths::state_dir() {
        if disk::create_dir_all(&dir).is_ok() {
            let _ = disk::write(dir.join(CHOSEN_FILE), format!("{id}\n"));
        }
    }
}

/// The engine named by the text of `engine.txt` (its first line), as a
/// known engine's id. Grid, which Maze replaced, reads as Maze.
fn id_in(text: &str) -> &'static str {
    let id = text.lines().next().unwrap_or_default().trim();
    let id = if id == "grid" { "maze" } else { id };
    let known = engine::choices().iter().find(|e| e.id() == id);
    known.map_or(BEST.id(), |e| e.id())
}

/// What `tool` (one that steers its routes: Sketch, Paint, Nudge, pairs)
/// says when `chosen` can't be steered and it uses the default engine
/// instead; `None` when it uses `chosen`.
pub(crate) fn steer_note(tool: &str, chosen: &'static dyn RouteEngine) -> Option<String> {
    let used = engine::steerable(chosen);
    (used.id() != chosen.id()).then(|| format!("{tool} uses the {} engine.", used.name()))
}

#[cfg(test)]
mod tests {
    use super::{id_in, steer_note};
    use ecad_core::engine::{MAZE, TOPOLOGICAL};

    #[test]
    fn the_file_names_a_known_engine_or_best_of_all() {
        assert_eq!(id_in("grid\n"), "maze");
        assert_eq!(id_in("maze\n"), "maze");
        assert_eq!(id_in("best\n"), "best");
        assert_eq!(id_in("  topo  \nmore"), "topo");
        assert_eq!(id_in("no-such-engine\n"), "best");
        assert_eq!(id_in(""), "best");
    }

    #[test]
    fn steering_tools_say_when_they_use_the_default() {
        assert_eq!(
            steer_note("Sketch", &MAZE).as_deref(),
            Some("Sketch uses the Topological engine.")
        );
        assert_eq!(steer_note("Sketch", &TOPOLOGICAL), None);
    }
}
