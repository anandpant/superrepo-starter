use std::rc::Rc;

use mallard_desktop_foundry::{FoundryConnector, FoundryModels};
use mallard_desktop_shell::composition::Composition;

pub fn composition() -> Composition {
    Composition {
        connectors: vec![Rc::new(FoundryConnector)],
        models: vec![Rc::new(FoundryModels)],
        ..Composition::new("mallard-foundry")
    }
}
