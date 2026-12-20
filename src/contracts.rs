//! Which contracts the player takes most often, from Game.log and the older logs next to it.
//! Nothing of it is stored or leaves this PC.

use crate::facts::Value;
use crate::gamelog;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

const OLDER_LOGS: &str = "logbackups"; // the game moves its last log there when it starts
const RECENT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const HABIT: usize = 5; // what was taken less often than this is no favorite

/// How the fact `contract_favorite` names the places.
pub const PLACES: [&str; 4] = ["first", "second", "third", "no"];

/// The missions that were accepted for each title. The game announces a mission again after
/// every reconnect, so we count their numbers, and not the notices.
type Taken = HashMap<String, HashSet<String>>;

#[derive(Default)]
pub struct Contracts {
    taken: Taken,
    older: Option<Receiver<Taken>>,
}

impl Contracts {
    /// Reads the older logs in the background: they can have hundreds of megabytes.
    pub fn new(log: Option<&Path>) -> Contracts {
        let folder = match log.and_then(Path::parent) {
            Some(folder) => folder.join(OLDER_LOGS),
            None => return Contracts::default(),
        };
        let (sender, older) = channel();
        std::thread::spawn(move || sender.send(read(&folder)));
        Contracts { taken: Taken::new(), older: Some(older) }
    }

    /// Looks at a line of the log. If it says that a new contract was accepted, this is its
    /// place among the favorites.
    pub fn line(&mut self, line: &str) -> Option<Value> {
        let (title, mission) = accepted(line)?;
        if let Some(older) = self.older.as_ref().and_then(|older| older.try_recv().ok()) {
            for (title, missions) in older {
                self.taken.entry(title).or_default().extend(missions);
            }
            self.older = None;
        }
        let is_new = self.taken.entry(title.clone()).or_default().insert(mission);
        let place = if is_new { self.place(&title) } else { None };
        Some(Value::Text(PLACES[place.unwrap_or(PLACES.len() - 1)].into()))
    }

    /// 0 for the favorite. Contracts that were taken equally often share a place.
    fn place(&self, title: &str) -> Option<usize> {
        let count = self.taken.get(title)?.len();
        let ahead = self.taken.values().filter(|missions| missions.len() > count).count();
        (count >= HABIT && ahead < PLACES.len() - 1).then_some(ahead)
    }
}

/// The title of a contract that was accepted, and the number of its mission.
fn accepted(line: &str) -> Option<(String, String)> {
    let title = gamelog::notice(line)?.strip_prefix("Contract Accepted: ")?.to_string();
    let (mission, _) = line.split_once("MissionId: [")?.1.split_once(']')?;
    Some((title, mission.into()))
}

/// Every contract in the recent logs in this folder.
fn read(folder: &Path) -> Taken {
    let is_recent = |path: &PathBuf| {
        let changed = std::fs::metadata(path).and_then(|data| data.modified()).ok();
        changed.and_then(|changed| changed.elapsed().ok()).map_or(false, |age| age < RECENT)
    };
    let mut taken = Taken::new();
    for path in crate::alerts::entries(folder).into_iter().filter(is_recent) {
        let text = std::fs::read(path).unwrap_or_default();
        for (title, mission) in String::from_utf8_lossy(&text).lines().filter_map(accepted) {
            taken.entry(title).or_default().insert(mission);
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(title: &str, mission: u32) -> String {
        format!(
            "<2026-08-27T16:09:57.093Z> [Notice] <SHUDEvent_OnNotification> Added notification \
             \"Contract Accepted:  {title}: \" [9] to queue. New queue size: 1, MissionId: [{mission}], \
             ObjectiveId: [] [Team_CoreGameplayFeatures]"
        )
    }

    fn accept(contracts: &mut Contracts, title: &str, mission: u32) -> String {
        match contracts.line(&line(title, mission)) {
            Some(Value::Text(place)) => place,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn ranks_what_is_taken_often() {
        let mut contracts = Contracts::default();
        let mut mission = 0;
        let mut take = |title: &str, times: u32| {
            (0..times)
                .map(|_| {
                    mission += 1;
                    accept(&mut contracts, title, mission)
                })
                .last()
                .unwrap()
        };
        assert_eq!(take("Bombs <EM4>[BP]</EM4>", 4), "no"); // not a habit yet
        assert_eq!(take("Bombs <EM4>[BP]</EM4>", 1), "first");
        assert_eq!(take("Boxes", 9), "first");
        assert_eq!(take("Bombs <EM4>[BP]</EM4>", 1), "second");
        assert_eq!(take("Pirates", 6), "second"); // as often as the bombs
        assert_eq!(take("Salvage", 5), "no"); // fourth
        assert_eq!(take("Pirates", 1), "second");
        assert_eq!(take("Bombs <EM4>[BP]</EM4>", 1), "second");
        assert_eq!(take("Salvage", 3), "second");
    }

    #[test]
    fn a_reconnect_is_not_a_new_contract() {
        let mut contracts = Contracts::default();
        for mission in 0..6 {
            accept(&mut contracts, "Boxes", mission);
        }
        assert_eq!(accept(&mut contracts, "Boxes", 5), "no");
        assert_eq!(accept(&mut contracts, "Boxes", 6), "first");
        assert_eq!(contracts.line("<2026> Contract Accepted: Boxes"), None);
    }

    #[test]
    fn reads_the_older_logs() {
        let folder = std::env::temp_dir().join(format!("star-parable-contracts-{}", std::process::id()));
        std::fs::create_dir_all(folder.join(OLDER_LOGS)).unwrap();
        let text: Vec<String> = (0..7).map(|mission| line("Boxes", mission % 6)).collect();
        std::fs::write(folder.join(OLDER_LOGS).join("Game Build(1).log"), text.join("\r\n")).unwrap();
        let taken = read(&folder.join(OLDER_LOGS));
        let mut contracts = Contracts::new(Some(&folder.join("Game.log")));
        let older = contracts.older.take().unwrap().recv().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((taken.len(), taken["Boxes"].len()), (1, 6));
        assert_eq!(older, taken);
    }
}
