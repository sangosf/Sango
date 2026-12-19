//! Regenerate constellations.json with the desktop's exact projection.
//! Run from the relay directory: rustc tools/export_constellations.rs -o <temp executable>
//! Then run that executable with constellations.json as its only argument.

#[allow(dead_code)]
#[path = "../../../crates/sango/src/ui/widgets/constellations.rs"]
mod desktop;

fn main() -> std::io::Result<()> {
    let path = std::env::args_os().nth(1).expect("output path");
    let rows = desktop::ALL
        .iter()
        .map(|constellation| {
            let stars = desktop::projected(constellation)
                .iter()
                .map(|(x, y, mag)| format!("[{x},{y},{mag}]"))
                .collect::<Vec<_>>()
                .join(",");
            let lines = constellation
                .lines
                .iter()
                .map(|(first, second)| format!("[{first},{second}]"))
                .collect::<Vec<_>>()
                .join(",");
            format!("  {{\"stars\":[{stars}],\"lines\":[{lines}]}}")
        })
        .collect::<Vec<_>>();
    std::fs::write(path, format!("[\n{}\n]\n", rows.join(",\n")))
}
