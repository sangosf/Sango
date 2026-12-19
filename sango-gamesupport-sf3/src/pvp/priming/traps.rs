//! Trap sets: the trap type, the measurement observer that rides along
//! in every set, and the merge of handlers sharing an address.

use sango_backend_melonds::Nds;

pub type Trap = (u32, Box<dyn FnMut(&mut Nds)>);

/// Extra traps a harness rides along in every set (`set_observer`).
static OBSERVER: std::sync::Mutex<Option<fn() -> Vec<Trap>>> = std::sync::Mutex::new(None);

/// Measurement only: traps that join every trap set installed from
/// here on (walk, lifecycle, feed), since a set replaces whatever
/// stood before. They must only read. A harness's step counters.
pub fn set_observer(traps: Option<fn() -> Vec<Trap>>) {
    *OBSERVER.lock().unwrap() = traps;
}

/// One trap per address: a set keeps only the last handler given
/// for an address, so handlers sharing one run in turn under it.
pub(crate) fn merge(mut traps: Vec<Trap>) -> Vec<Trap> {
    if let Some(observer) = *OBSERVER.lock().unwrap() {
        traps.extend(observer());
    }
    let mut sites: Vec<(u32, Vec<Box<dyn FnMut(&mut Nds)>>)> = Vec::new();
    for (site, handler) in traps {
        match sites.iter_mut().find(|(s, _)| *s == site) {
            Some((_, handlers)) => handlers.push(handler),
            None => sites.push((site, vec![handler])),
        }
    }
    sites
        .into_iter()
        .map(|(site, mut handlers)| {
            if handlers.len() == 1 {
                return (site, handlers.pop().unwrap());
            }
            let all: Box<dyn FnMut(&mut Nds)> = Box::new(move |nds: &mut Nds| {
                for handler in handlers.iter_mut() {
                    handler(nds);
                }
            });
            (site, all)
        })
        .collect()
}
