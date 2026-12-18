use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::Entity;

const NAME: &str = "friendly_name";
const UNIT: &str = "unit_of_measurement";

/// Domains offered as favourites: those with an action and those worth reading.
const LISTED: &[&str] = &[
    "alarm_control_panel",
    "automation",
    "binary_sensor",
    "button",
    "climate",
    "cover",
    "device_tracker",
    "fan",
    "group",
    "humidifier",
    "input_boolean",
    "input_button",
    "input_number",
    "input_select",
    "input_text",
    "lawn_mower",
    "light",
    "lock",
    "media_player",
    "number",
    "person",
    "remote",
    "scene",
    "script",
    "select",
    "sensor",
    "siren",
    "sun",
    "switch",
    "timer",
    "update",
    "vacuum",
    "valve",
    "water_heater",
    "weather",
];

/// What a click on a favourite does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Activation {
    Call(&'static str, &'static str),
    /// The service depends on the state, which is not known.
    NeedsState,
    Nothing,
}

pub(crate) fn activation(entity_id: &str, state: Option<&str>) -> Activation {
    use Activation::{Call, NeedsState, Nothing};
    match domain(entity_id) {
        "light" | "switch" | "fan" | "input_boolean" | "automation" | "climate" | "group"
        | "humidifier" | "media_player" | "remote" | "siren" => Call("homeassistant", "toggle"),
        "scene" => Call("scene", "turn_on"),
        "script" => Call("script", "turn_on"),
        "button" => Call("button", "press"),
        "input_button" => Call("input_button", "press"),
        "cover" => Call("cover", "toggle"),
        "valve" => Call("valve", "toggle"),
        // Unlocking is only ever the answer to a lock known to be locked.
        "lock" => match state {
            Some("locked" | "locking") => Call("lock", "unlock"),
            Some("unlocked" | "unlocking" | "open" | "opening" | "jammed") => Call("lock", "lock"),
            Some(_) => Nothing,
            None => NeedsState,
        },
        "vacuum" => match state {
            Some("cleaning") => Call("vacuum", "return_to_base"),
            Some("docked" | "idle" | "paused" | "returning") => Call("vacuum", "start"),
            Some(_) => Nothing,
            None => NeedsState,
        },
        "lawn_mower" => match state {
            Some("mowing") => Call("lawn_mower", "dock"),
            Some("docked" | "paused" | "returning") => Call("lawn_mower", "start_mowing"),
            Some(_) => Nothing,
            None => NeedsState,
        },
        _ => Nothing,
    }
}

fn domain(entity_id: &str) -> &str {
    entity_id.split('.').next().unwrap_or_default()
}

/// One malformed id would make Home Assistant refuse the whole subscription.
pub(crate) fn is_entity_id(id: &str) -> bool {
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    id.split_once('.')
        .is_some_and(|(domain, object)| valid(domain) && valid(object))
}

#[derive(Default)]
struct Raw {
    state: String,
    name: Option<String>,
    unit: Option<String>,
}

impl Raw {
    fn add(&mut self, state: Compressed) {
        if let Some(value) = state.s {
            self.state = value;
        }
        let text = |key| {
            let value: &Value = state.a.get(key)?;
            Some(value.as_str().map(str::to_owned))
        };
        if let Some(name) = text(NAME) {
            self.name = name;
        }
        if let Some(unit) = text(UNIT) {
            self.unit = unit;
        }
    }
}

/// `subscribe_entities` events: "a" adds, "c" changes, "r" removes.
#[derive(Deserialize)]
pub(crate) struct EntitiesEvent {
    #[serde(default)]
    a: HashMap<String, Compressed>,
    #[serde(default)]
    c: HashMap<String, Diff>,
    #[serde(default)]
    r: Vec<String>,
}

#[derive(Deserialize, Default)]
struct Compressed {
    s: Option<String>,
    #[serde(default)]
    a: Map<String, Value>,
}

#[derive(Deserialize)]
struct Diff {
    #[serde(rename = "+", default)]
    add: Compressed,
    #[serde(rename = "-", default)]
    remove: Removed,
}

#[derive(Deserialize, Default)]
struct Removed {
    #[serde(default)]
    a: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Store(HashMap<String, Raw>);

impl Store {
    pub fn apply(&mut self, event: EntitiesEvent) {
        for (id, state) in event.a {
            let mut raw = Raw::default();
            raw.add(state);
            self.0.insert(id, raw);
        }
        for (id, diff) in event.c {
            let Some(raw) = self.0.get_mut(&id) else {
                continue;
            };
            for key in &diff.remove.a {
                match key.as_str() {
                    NAME => raw.name = None,
                    UNIT => raw.unit = None,
                    _ => {}
                }
            }
            raw.add(diff.add);
        }
        for id in event.r {
            self.0.remove(&id);
        }
    }

    pub fn state(&self, entity_id: &str) -> Option<&str> {
        self.0.get(entity_id).map(|raw| raw.state.as_str())
    }

    pub fn entities(&self, order: &[String]) -> Vec<Entity> {
        let entity = |id: &String| {
            let raw = self.0.get(id)?;
            Some(Entity {
                entity_id: id.clone(),
                name: raw.name.clone().unwrap_or_else(|| id.clone()),
                state: raw.state.clone(),
                unit: raw.unit.clone(),
            })
        };
        order.iter().filter_map(entity).collect()
    }
}

/// An item of a `get_states` result.
#[derive(Deserialize)]
pub(crate) struct FullState {
    pub entity_id: String,
    pub state: String,
    #[serde(default)]
    attributes: Attributes,
}

#[derive(Deserialize, Default)]
struct Attributes {
    friendly_name: Option<Value>,
    unit_of_measurement: Option<Value>,
}

pub(crate) fn list(states: Vec<FullState>) -> Vec<Entity> {
    let text = |value: Option<Value>| value.and_then(|v| v.as_str().map(str::to_owned));
    let mut entities: Vec<Entity> = states
        .into_iter()
        .filter(|state| LISTED.contains(&domain(&state.entity_id)))
        .map(|state| Entity {
            name: text(state.attributes.friendly_name).unwrap_or_else(|| state.entity_id.clone()),
            unit: text(state.attributes.unit_of_measurement),
            entity_id: state.entity_id,
            state: state.state,
        })
        .collect();
    entities.sort_by_cached_key(|entity| (entity.name.to_lowercase(), entity.entity_id.clone()));
    entities
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn apply(store: &mut Store, event: Value) {
        store.apply(serde_json::from_value(event).unwrap());
    }

    #[test]
    fn applies_diffs() {
        let order = ["sensor.t", "light.a", "light.gone"].map(str::to_owned);
        let mut store = Store::default();
        let temperature = json!({
            "s": "20",
            "a": {"friendly_name": "Temp", "unit_of_measurement": "°C"},
            "c": "x",
            "lc": 1,
        });
        apply(
            &mut store,
            json!({"a": {
                "light.a": {"s": "off", "a": {"friendly_name": "Lamp"}, "c": "ctx", "lc": 1.5},
                "sensor.t": temperature,
            }}),
        );
        let entities = store.entities(&order);
        assert_eq!(entities.len(), 2);
        assert_eq!(entities[0].unit.as_deref(), Some("°C"));
        assert_eq!(entities[1].name, "Lamp");
        assert_eq!(entities[1].state, "off");

        apply(
            &mut store,
            json!({"c": {
                "light.a": {"+": {"s": "on", "lc": 2, "c": {"id": "y"}, "a": {"brightness": 3}}},
                "sensor.t": {"+": {"lu": 3}, "-": {"a": ["unit_of_measurement", "friendly_name"]}},
                "light.unknown": {"+": {"s": "on"}},
            }}),
        );
        let entities = store.entities(&order);
        assert_eq!(entities[1].state, "on");
        assert_eq!(entities[1].name, "Lamp");
        assert_eq!(entities[0].name, "sensor.t");
        assert_eq!(entities[0].unit, None);
        assert_eq!(entities[0].state, "20");

        apply(&mut store, json!({"r": ["light.a"]}));
        assert_eq!(store.state("light.a"), None);
        assert_eq!(store.entities(&order).len(), 1);
    }

    #[test]
    fn maps_activation() {
        use Activation::{Call, NeedsState, Nothing};
        for (id, state, expected) in [
            ("light.a", None, Call("homeassistant", "toggle")),
            ("switch.a", Some("on"), Call("homeassistant", "toggle")),
            ("fan.a", None, Call("homeassistant", "toggle")),
            ("input_boolean.a", None, Call("homeassistant", "toggle")),
            ("scene.a", None, Call("scene", "turn_on")),
            ("script.a", None, Call("script", "turn_on")),
            ("button.a", None, Call("button", "press")),
            ("input_button.a", None, Call("input_button", "press")),
            ("cover.a", Some("open"), Call("cover", "toggle")),
            ("lock.a", Some("locked"), Call("lock", "unlock")),
            ("lock.a", Some("unlocked"), Call("lock", "lock")),
            ("lock.a", Some("unavailable"), Nothing),
            ("lock.a", None, NeedsState),
            ("vacuum.a", Some("docked"), Call("vacuum", "start")),
            (
                "vacuum.a",
                Some("cleaning"),
                Call("vacuum", "return_to_base"),
            ),
            ("sensor.a", Some("1"), Nothing),
            ("nonsense", None, Nothing),
        ] {
            assert_eq!(activation(id, state), expected, "{id} {state:?}");
        }
    }

    #[test]
    fn validates_entity_ids() {
        assert!(is_entity_id("light.living_room_2"));
        for bad in [
            "",
            "light",
            "light.",
            ".a",
            "light.a.b",
            "Light.a",
            "light.a b",
            "all",
        ] {
            assert!(!is_entity_id(bad), "{bad}");
        }
    }

    #[test]
    fn lists_sorted_and_filtered() {
        let states = json!([
            {"entity_id": "light.z", "state": "on", "attributes": {"friendly_name": "zeta"}},
            {"entity_id": "zone.home", "state": "0", "attributes": {}},
            {
                "entity_id": "sensor.a",
                "state": "1",
                "attributes": {"friendly_name": "Alpha", "unit_of_measurement": "W"},
            },
            {"entity_id": "switch.m", "state": "off", "attributes": {"friendly_name": null}},
        ]);
        let entities = list(serde_json::from_value(states).unwrap());
        let ids: Vec<_> = entities.iter().map(|e| e.entity_id.as_str()).collect();
        assert_eq!(ids, ["sensor.a", "switch.m", "light.z"]);
        assert_eq!(entities[0].unit.as_deref(), Some("W"));
    }
}
