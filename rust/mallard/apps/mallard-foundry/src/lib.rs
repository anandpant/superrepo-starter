use std::rc::Rc;

use mallard_desktop_foundry::{FoundryConnector, FoundryModels};
use mallard_desktop_shell::composition::Composition;

pub fn composition() -> Composition {
    Composition {
        app_id: "mallard-foundry",
        connectors: vec![Rc::new(FoundryConnector)],
        models: vec![Rc::new(FoundryModels)],
        features: vec![],
        agents: None,
        engine: None,
        sql: None,
    }
}
