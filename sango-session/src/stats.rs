//! Host-provided destination for completed statistics. Sessions own no cache paths.

pub trait StatsSink: sango_platform::WasmNotSend + sango_platform::WasmNotSync {
    fn record(&self, replay_key: &std::path::Path, stats: &sango_match::analysis::MatchStats) -> std::io::Result<()>;
}
