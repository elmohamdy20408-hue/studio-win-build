// SPDX-License-Identifier: AGPL-3.0-or-later
//! Source/unit harness only. These candidates have no UI binding yet.
//! Run: cargo test -p concat-host --example elmohamdy_working_titles_followup_check
#[path = "../../concat/src/studio/elmohamdy_working_titles_staged.rs"]
mod staged;
#[path = "../../concat/src/studio/elmohamdy_working_titles_emphasis.rs"]
mod emphasis;
fn main() {
    println!("Source-only candidates: {} and {}. Run this example as a test harness; no UI/B qualification.", staged::CARD_ID, emphasis::CARD_ID);
}
