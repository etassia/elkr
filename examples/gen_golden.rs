//! Regenerate the pinned DIM 0.2 layout goldens:
//!     cargo run --example gen_golden

fn main() {
    for name in ["expressg-person", "expressg-total-over"] {
        let input = std::fs::read_to_string(format!("tests/fixtures/{name}.json")).unwrap();
        let laid = elkr::dim::layout_document(&input).unwrap();
        std::fs::create_dir_all("tests/golden").unwrap();
        std::fs::write(format!("tests/golden/{name}.laid.json"), laid).unwrap();
        println!("wrote tests/golden/{name}.laid.json");
    }
}
