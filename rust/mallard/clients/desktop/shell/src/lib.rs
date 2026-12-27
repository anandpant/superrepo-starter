macro_rules! ask_bill {
    () => {
        "Ask Bill"
    };
}

macro_rules! notebook {
    () => {
        "Notebook"
    };
}

pub mod app;
pub mod art;
pub mod ask;
pub mod assets;
mod bill_page;
pub mod composition;
#[cfg(target_os = "macos")]
mod dock;
pub mod home;
mod launch;
pub mod notebook;
pub mod plain_errors;
mod profile;
pub mod runtime;
pub mod sources;
pub mod workbench;

pub use launch::launch;
