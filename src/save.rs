use crate::game::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
const VERSION: u32 = 1;
#[derive(Serialize, Deserialize)]
struct Save {
    version: u32,
    game: Game,
}
pub fn write(path: &Path, game: &Game) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(&Save {
        version: VERSION,
        game: game.clone(),
    })
    .map_err(|e| e.to_string())?;
    store_bytes(path, &json)
}
pub fn read(path: &Path) -> Result<Game, String> {
    let bytes = load_bytes(path)?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("Save file is too large".into());
    }
    let save: Save =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid save format".to_string())?;
    if save.version != VERSION {
        return Err("Incompatible save version".into());
    }
    let mut g = save.game;
    let mut entries = g.wave_entries;
    entries.sort_unstable();
    if !(1..=3).contains(&g.age)
        || g.wave > LAST_WAVE
        || entries != std::array::from_fn(|i| i)
        || g.spawn_left > 50
        || g.buildings.len() > 121
        || g.enemies.len() > 1000
        || g.guards.len() > 1000
        || g.civilians.len() > 1000
        || !g.keep_hp.is_finite()
        || g.keep_hp < 0.
        || g.stock.wood < 0
        || g.stock.food < 0
        || g.stock.stone < 0
    {
        return Err("Invalid save data".into());
    }
    if g.buildings.iter().any(|b| {
        !b.cell.inside()
            || !(1..=3).contains(&b.level)
            || !b.damage.is_finite()
            || b.damage < 0.
            || b.damage > b.max_hp()
    }) || g.enemies.iter().any(|e| {
        e.lane >= ENEMY_ENTRIES.len()
            || e.waypoint > 8
            || e.pos.iter().any(|n| !n.is_finite())
            || e.approach
                .is_some_and(|p| p.iter().any(|n| !n.is_finite()) || !navigable(p))
    }) || g
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Keep)
        .count()
        != 1
        || g.civilians.iter().any(|c| {
            !c.hp.is_finite()
                || c.hp < 0.
                || c.hp > CIVILIAN_HP
                || c.pos.iter().any(|n| !n.is_finite())
                || !c.cargo.covers(Stock::default())
                || !c.stockpile.covers(Stock::default())
        })
        || g.guards.iter().any(|guard| {
            !guard.regen_delay.is_finite()
                || guard.regen_delay < 0.
                || guard
                    .order
                    .as_ref()
                    .is_some_and(|order| order.destination.iter().any(|n| !n.is_finite()))
        })
    {
        return Err("Invalid saved map".into());
    }
    // Move old quarries off the mountain art without changing their identity,
    // workers, upgrades, damage or the player's resources. The save stays intact.
    for index in 0..g.buildings.len() {
        let building = &g.buildings[index];
        if building.kind != BuildingKind::Quarry || quarry_site(building.cell) {
            continue;
        }
        let origin = building.cell;
        let site = (0..MAP_SIZE)
            .flat_map(|x| (0..MAP_SIZE).map(move |y| Cell(x, y)))
            .filter(|&cell| quarry_site(cell) && g.building_at(cell).is_none())
            .min_by_key(|cell| (cell.0 - origin.0).pow(2) + (cell.1 - origin.1).pow(2))
            .ok_or("No free ground beside stone deposits for a saved quarry")?;
        g.buildings[index].cell = site;
    }
    if g.buildings
        .iter()
        .any(|b| matches!(terrain(b.cell), Land::Water | Land::Bridge))
    {
        return Err("Saved buildings overlap the updated river map".into());
    }
    g.ensure_civilians();
    Ok(g)
}

pub fn exists(path: &Path) -> bool {
    path.is_file()
}
fn load_bytes(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("Unable to read save: {e}"))
}
fn store_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&temp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn castle_deliveries_resume_without_losing_or_duplicating_cargo() {
        let path =
            std::env::temp_dir().join(format!("little-realm-hauling-{}.json", std::process::id()));
        let mut game = Game::default();
        game.build(BuildingKind::Depot, Cell(3, 6)).unwrap();
        for _ in 0..240 {
            game.tick(0.025);
        }
        assert!(game.civilians[0].cargo.wood > 0);
        assert_eq!(
            game.civilians[0].dropoff,
            Some(game.building_at(Cell(3, 6)).unwrap().id)
        );
        game.civilians[0].stockpile = Stock::new(5, 0, 0);
        write(&path, &game).unwrap();
        let original = fs::read(&path).unwrap();
        let mut loaded = read(&path).unwrap();
        for _ in 0..800 {
            game.tick(0.025);
            loaded.tick(0.025);
        }
        assert_eq!(
            serde_json::to_string(&game).unwrap(),
            serde_json::to_string(&loaded).unwrap()
        );
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn legacy_workers_default_to_empty_loads_without_changing_their_bank() {
        let path = std::env::temp_dir().join(format!(
            "little-realm-legacy-hauling-{}.json",
            std::process::id()
        ));
        let game = Game::default();
        write(&path, &game).unwrap();
        let mut json: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        for worker in json["game"]["civilians"].as_array_mut().unwrap() {
            let fields = worker.as_object_mut().unwrap();
            for name in ["cargo", "stockpile", "dropoff"] {
                fields.remove(name);
            }
        }
        fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        let loaded = read(&path).unwrap();
        assert_eq!(loaded.stock, game.stock);
        assert!(loaded.civilians.iter().all(|c| c.cargo == Stock::default()
            && c.stockpile == Stock::default()
            && c.dropoff.is_none()));
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn wave_choices_roundtrip_and_invalid_entries_are_rejected() {
        let path = std::env::temp_dir().join(format!(
            "little-realm-wave-entries-{}.json",
            std::process::id()
        ));
        let mut game = Game {
            wave: 3,
            wave_rng: 42,
            ..Game::default()
        };
        game.start_wave();
        game.tick(0.025);
        write(&path, &game).unwrap();
        let mut loaded = read(&path).unwrap();
        for _ in 0..60 {
            game.tick(0.025);
            loaded.tick(0.025);
        }
        assert_eq!(
            serde_json::to_string(&loaded).unwrap(),
            serde_json::to_string(&game).unwrap()
        );
        // Continue several waves after loading, not just the remaining spawns.
        for _ in 0..3 {
            game.phase = Phase::Planning;
            loaded.phase = Phase::Planning;
            game.start_wave();
            loaded.start_wave();
            assert_eq!(loaded.wave_entries, game.wave_entries);
            assert_eq!(loaded.wave_rng, game.wave_rng);
        }
        for invalid in [[0, 0, 2], [0, 1, ENEMY_ENTRIES.len()]] {
            let mut corrupt = game.clone();
            corrupt.wave_entries = invalid;
            write(&path, &corrupt).unwrap();
            let before = fs::read(&path).unwrap();
            assert!(read(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), before);
        }
        game.enemies[0].lane = ENEMY_ENTRIES.len();
        write(&path, &game).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(read(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn legacy_saves_keep_their_current_wave_entry_order() {
        let path = std::env::temp_dir().join(format!(
            "little-realm-legacy-wave-{}.json",
            std::process::id()
        ));
        for previous_wave in [0, 3, 5] {
            let mut game = Game {
                wave: previous_wave,
                ..Game::default()
            };
            game.start_wave();
            game.wave_entries = [0, 1, 2];
            game.wave_rng = 0;
            game.tick(0.025);
            write(&path, &game).unwrap();
            let mut json: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let fields = json["game"].as_object_mut().unwrap();
            fields.remove("wave_entries");
            fields.remove("wave_rng");
            fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
            let mut loaded = read(&path).unwrap();
            while game.spawn_left > 0 {
                game.spawn_clock = 0.;
                loaded.spawn_clock = 0.;
                game.tick(0.001);
                loaded.tick(0.001);
                assert_eq!(
                    loaded.enemies.last().unwrap().lane,
                    game.enemies.last().unwrap().lane
                );
            }
            assert_eq!(
                serde_json::to_value(&loaded).unwrap(),
                serde_json::to_value(&game).unwrap()
            );
        }
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn old_quarries_move_off_mountains_without_losing_progress_or_overwriting_the_save() {
        let path =
            std::env::temp_dir().join(format!("little-realm-quarry-{}.json", std::process::id()));
        let mut game = Game::default();
        game.build(BuildingKind::Quarry, Cell(1, 0)).unwrap();
        let quarry = game.buildings.last_mut().unwrap();
        quarry.cell = Cell(0, 1); // The former placement rule put it on the deposit.
        quarry.level = 2;
        quarry.damage = 45.;
        quarry.construction = 0.;
        let id = quarry.id;
        game.ensure_civilians();
        let worker = game
            .civilians
            .iter()
            .find(|c| c.home == id)
            .unwrap()
            .clone();
        write(&path, &game).unwrap();
        let original = fs::read(&path).unwrap();
        let restored = read(&path).unwrap();
        let quarry = restored.buildings.iter().find(|b| b.id == id).unwrap();
        assert_eq!(quarry.cell, Cell(1, 0));
        assert_eq!(quarry.level, 2);
        assert_eq!(quarry.damage, 45.);
        assert_eq!(restored.stock, game.stock);
        let restored_worker = restored.civilians.iter().find(|c| c.home == id).unwrap();
        assert_eq!(restored_worker.id, worker.id);
        assert_eq!(restored_worker.hp, worker.hp);
        assert!(restored.building_at(Cell(0, 1)).is_none());
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn invalid_save_leaves_current_game_untouched() {
        let path =
            std::env::temp_dir().join(format!("little-realm-test-{}.json", std::process::id()));
        let g = Game::default();
        write(&path, &g).unwrap();
        assert_eq!(read(&path).unwrap().stock, g.stock);
        let mut old_map = g.clone();
        old_map.buildings.last_mut().unwrap().cell = Cell(1, 4);
        write(&path, &old_map).unwrap();
        let original = fs::read(&path).unwrap();
        assert!(read(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        fs::write(&path, b"{broken").unwrap();
        assert!(read(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}
