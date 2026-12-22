pub mod ask;
pub mod local;
pub mod place;

use mallard_agent_tools::INSTRUCTIONS;

use place::Place;

pub const SYSTEM: &str = "You are Bill, the analyst built into Mallard. Answer the user's questions about their data with the Mallard tools, and ground every claim in a read. When you have the answer, write it for the user in short Markdown, then record it with the answer tool in the same reply.";

pub fn system_prompt(place: &impl Place) -> String {
    format!(
        "{SYSTEM}\n\n{}\n\n{INSTRUCTIONS}\n\nThe journey for each question is already open, so the question argument can be left out.",
        place.guide(),
    )
}
