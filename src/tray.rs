use std::collections::HashMap;

use ha_client::Entity;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem},
};

use crate::i18n::Strings;

pub const OPEN: &str = "open";
pub const SETTINGS: &str = "settings";
pub const QUIT: &str = "quit";
pub const ENTITY_PREFIX: &str = "entity:";

enum Item {
    Toggle(CheckMenuItem),
    Action(MenuItem),
}

pub struct Tray {
    icon: TrayIcon,
    items: HashMap<String, Item>,
    /// What the current menu was built for; anything else only updates labels.
    layout: Vec<String>,
}

impl Tray {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            icon: TrayIconBuilder::new()
                .with_tooltip("home-rust")
                .with_icon(Icon::from_resource(1, None)?)
                .with_menu_on_left_click(false)
                .build()?,
            items: HashMap::new(),
            layout: Vec::new(),
        })
    }

    pub fn update(&mut self, strings: &Strings, entities: &[Entity], online: bool) {
        let layout: Vec<String> = std::iter::once(strings.open.to_owned())
            .chain(entities.iter().map(|entity| entity.entity_id.clone()))
            .collect();
        if layout != self.layout {
            self.rebuild(strings, entities);
            self.layout = layout;
        }
        for entity in entities {
            let usable = online && has_action(&entity.entity_id) && entity.state != "unavailable";
            let label = label(entity, strings);
            match self.items.get(&entity.entity_id) {
                Some(Item::Toggle(item)) => {
                    item.set_text(label);
                    item.set_enabled(usable);
                    item.set_checked(is_on(&entity.state));
                }
                Some(Item::Action(item)) => {
                    item.set_text(label);
                    item.set_enabled(usable);
                }
                None => {}
            }
        }
        let tooltip = if online {
            "home-rust".to_owned()
        } else {
            format!("home-rust ({})", strings.offline)
        };
        let _ = self.icon.set_tooltip(Some(tooltip));
    }

    fn rebuild(&mut self, strings: &Strings, entities: &[Entity]) {
        let menu = Menu::new();
        self.items.clear();
        // Appending only fails for an item that already has a parent.
        let add = |item: &dyn IsMenuItem| drop(menu.append(item));
        add(&MenuItem::with_id(OPEN, strings.open, true, None));
        add(&PredefinedMenuItem::separator());
        for entity in entities {
            let id = format!("{ENTITY_PREFIX}{}", entity.entity_id);
            let item = if is_toggle(&entity.entity_id) {
                let item = CheckMenuItem::with_id(id, "", true, false, None);
                add(&item);
                Item::Toggle(item)
            } else {
                let item = MenuItem::with_id(id, "", true, None);
                add(&item);
                Item::Action(item)
            };
            self.items.insert(entity.entity_id.clone(), item);
        }
        if !entities.is_empty() {
            add(&PredefinedMenuItem::separator());
        }
        add(&MenuItem::with_id(SETTINGS, strings.settings, true, None));
        add(&MenuItem::with_id(QUIT, strings.quit, true, None));
        self.icon.set_menu(Some(Box::new(menu)));
    }
}

fn domain(entity_id: &str) -> &str {
    entity_id.split('.').next().unwrap_or_default()
}

fn is_toggle(entity_id: &str) -> bool {
    matches!(
        domain(entity_id),
        "light"
            | "switch"
            | "fan"
            | "input_boolean"
            | "automation"
            | "humidifier"
            | "siren"
            | "media_player"
            | "climate"
            | "water_heater"
            | "remote"
    )
}

fn has_action(entity_id: &str) -> bool {
    is_toggle(entity_id)
        || matches!(
            domain(entity_id),
            "scene" | "script" | "button" | "input_button" | "cover" | "lock"
        )
}

fn is_on(state: &str) -> bool {
    !matches!(state, "off" | "unavailable" | "unknown" | "standby" | "")
}

fn label(entity: &Entity, strings: &Strings) -> String {
    const MAX_CHARS: usize = 48;
    let mut name: String = entity.name.chars().take(MAX_CHARS).collect();
    if entity.name.chars().count() > MAX_CHARS {
        name.push('…');
    }
    let stateless = matches!(
        domain(&entity.entity_id),
        "scene" | "script" | "button" | "input_button"
    );
    let text = if entity.state == "unavailable" {
        format!("{name} ({})", strings.unavailable)
    } else if stateless || is_toggle(&entity.entity_id) {
        name
    } else {
        match &entity.unit {
            Some(unit) => format!("{name}: {} {unit}", entity.state),
            None => format!("{name}: {}", entity.state),
        }
    };
    // Windows reads a single ampersand as a keyboard shortcut.
    text.replace('&', "&&").replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n;

    fn text(id: &str, name: &str, state: &str, unit: Option<&str>) -> String {
        let entity = Entity {
            entity_id: id.into(),
            name: name.into(),
            state: state.into(),
            unit: unit.map(Into::into),
        };
        label(&entity, i18n::strings("en"))
    }

    #[test]
    fn labels() {
        assert_eq!(text("light.a", "Desk & shelf", "on", None), "Desk && shelf");
        assert_eq!(
            text("sensor.t", "Hall", "21.5", Some("°C")),
            "Hall: 21.5 °C"
        );
        assert_eq!(
            text("light.a", "Desk", "unavailable", None),
            "Desk (unavailable)"
        );
        assert_eq!(
            text("light.a", &"x".repeat(99), "on", None).chars().count(),
            49
        );
    }

    #[test]
    fn sensors_have_no_action() {
        assert!(!has_action("sensor.power"));
        assert!(has_action("lock.door"));
    }
}
