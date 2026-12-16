//! sango-gamesupport-sf3's rollback_cost for the OpenGL display: the
//! same rollback workload, with the frame read-out taken out of the
//! timed region, a per-step split of drawn steps (core,
//! present, GPU wait), and RC_SHARE=1: frames presented through shared
//! Vulkan images as the app does (share_write), not read back.
//!
//!     rollback_cost_gl <rom.nds> <save0> <save1> [ticks 3000] [lag 0 3 5]
//!
//! RC_GL=classic|compute[:scale[:output]]  OpenGL display renderer
//! RC_SHARE=1      shared images (needs RC_GL), sized to the output frame
//! RC_WIN=0        with RC_SHARE: don't sample the shown image on the
//!                 wgpu side (by default a copy per tick, as a window would)
//! RC_TICKLOG=f    per tick: lag depth steps step_us present_us gpu_wait_us advance_us
//! RC_PICTURES=p   each lag's per-tick picture hashes, one per line, in
//!                 <p><lag>.txt: the frame read out (soft, readback) or,
//!                 with RC_SHARE, the shown shared image read back through
//!                 wgpu (outside the timed region either way)
//! RC_REMOTE_AUDIO=1  keep the remote seat's sound (a live match mutes it)

#[path = "../src/platform/video/gpu_share.rs"]
mod gpu_share;

use sango_match::{keys, HostInput};

/// The opponent: taps a key now and then, as a player does.
struct Bot {
    t: u32,
}

impl Bot {
    fn next(&mut self) -> u32 {
        self.t += 1;
        let cycle = [keys::L, 0, keys::A, keys::A, keys::RIGHT, keys::UP, keys::A, keys::B, keys::B, keys::LEFT, keys::A, keys::B];
        let slot = self.t / 20;
        if self.t % 20 < 4 {
            cycle[slot as usize % cycle.len()]
        } else {
            0
        }
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p) as usize]
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn gpu() -> Gpu {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
    let adapter = futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("vulkan adapter");
    println!("adapter: {:?}", adapter.get_info().name);
    let (device, queue) = futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    Gpu { device, queue }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rom = std::fs::read(&args[0]).expect("rom");
    let saves = [
        std::fs::read(&args[1]).expect("save0"),
        std::fs::read(&args[2]).expect("save1"),
    ];
    let ticks: u32 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(3000);
    let lags: Vec<usize> = if args.len() > 4 {
        args[4..].iter().map(|s| s.parse().unwrap()).collect()
    } else {
        vec![0, 3, 5]
    };
    let game = *sango_gamesupport_sf3::FAMILIES
        .iter()
        .flat_map(|f| f.games.iter())
        .find(|g| &rom[0xc..0x10] == g.rom_code && rom[0x1e] == g.revision)
        .expect("not a registered Star Force 3 cart");
    let rtc = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
    let env_on = |k: &str| std::env::var(k).map(|v| v != "0" && !v.is_empty()).unwrap_or(false);

    // GL settings.
    let gl = std::env::var("RC_GL").ok();
    let (gl_kind, gl_scale, gl_out) = match &gl {
        Some(s) => {
            let mut it = s.split(':');
            let kind = it.next().unwrap_or("classic").to_string();
            let scale: u8 = it.next().and_then(|v| v.parse().ok()).unwrap_or(1);
            let out: u8 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            (kind, scale, out)
        }
        None => (String::new(), 1, 0),
    };
    let gl_on = gl.is_some();
    let share_on = gl_on && env_on("RC_SHARE");
    let win_on = share_on && std::env::var("RC_WIN").map(|v| v != "0").unwrap_or(true);
    let out_px = if gl_out == 0 || gl_out > gl_scale { gl_scale } else { gl_out } as u32;
    let gpu = if share_on { Some(gpu()) } else { None };
    let mut ticklog = std::env::var("RC_TICKLOG").ok().map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));

    let pictures_prefix = std::env::var("RC_PICTURES").ok();
    let mut reference: Option<Vec<u64>> = None;
    for lag in lags {
        let mut pictures: Vec<u64> = Vec::new();
        let mut rolled: Vec<bool> = Vec::new();
        let t = std::time::Instant::now();
        let mut m = game
            .pvp
            .start(sango_match::StartConfig {
                roms: [&rom, &rom],
                saves: [Some(&saves[0]), Some(&saves[1])],
                firmware_colors: [None; 2],
                rng_seed: *b"sango-sf3-test01",
                rtc,
                match_type: (0, 0),
                peer_rom: sango_match::PeerRom {
                    code: *game.rom_code,
                    revision: game.revision,
                },
                local_player: 0,
                present_delay: 0,
                audio: None,
                cancel: None,
            })
            .expect("match");
        println!("lag {lag}: primed in {:.1?}", t.elapsed());
        // As a live match does: the remote seat makes no sound for the
        // host (RC_REMOTE_AUDIO=1 keeps it, for comparisons).
        if std::env::var_os("RC_REMOTE_AUDIO").is_none() {
            m.with_link(|link| link.side(1).set_host_audio(false));
        }
        if gl_on {
            let ok = m.set_display_renderer(sango_match::DisplayRenderer {
                kind: if gl_kind == "compute" {
                    sango_match::DisplayRendererKind::OpenGlCompute
                } else {
                    sango_match::DisplayRendererKind::OpenGl
                },
                scale: gl_scale,
                hires_coordinates: true,
                better_polygons: false,
                output_scale: gl_out,
            });
            println!("lag {lag}: display renderer {gl_kind} x{gl_scale} out x{out_px}: {ok}; share {share_on} window-sample {win_on}");
        }
        // The shared images, at the output frame's size (as the app sizes
        // them from the frames it gets), made per match.
        let images = gpu.as_ref().map(|g| {
            gpu_share::SharedImages::new(&g.device, &g.queue, 512 * out_px, 192 * out_px, wgpu::TextureFormat::Rgba8Unorm)
                .expect("shared images")
        });
        // The window's own target, sampled into from the shown image.
        let win_tex = gpu.as_ref().filter(|_| win_on).map(|g| {
            g.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: 512 * out_px, height: 192 * out_px, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        });
        // A mappable copy of the shown image, for RC_PICTURES with RC_SHARE.
        let pic_buf = gpu.as_ref().filter(|_| pictures_prefix.is_some()).map(|g| {
            g.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (512 * out_px * 4 * 192 * out_px) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let _ = m.take_work();
        let mut spare = Vec::new();

        let mut me = Bot { t: 7 };
        let mut them = Bot { t: 0 };
        let mut wire = std::collections::VecDeque::new();
        let mut by_depth: std::collections::BTreeMap<u32, Vec<f64>> = Default::default();
        let mut total = sango_match::Work::default();
        // Single-step drawn ticks (no rollback): step, present, gpu wait.
        let (mut s_step, mut s_present, mut s_wait) = (Vec::new(), Vec::new(), Vec::new());
        // Depth-3 ticks: present and wait of the tick.
        let (mut d3_present, mut d3_wait) = (Vec::new(), Vec::new());
        let mut readout = Vec::new();
        let mut shown_frames = 0u32;
        let mut slow = 0;
        for _ in 0..ticks {
            let mut shared_hash = 0u64;
            wire.push_back(HostInput {
                keys: them.next(),
                touch: None,
            });
            while wire.len() > lag {
                m.add_remote_input(wire.pop_front().unwrap(), 0);
            }
            if let Some(im) = &images {
                // The app gives the share every tick before taking the frame.
                m.set_display_share(Some(im.share.clone()));
            }
            let start = std::time::Instant::now();
            let input = m.prepare(HostInput {
                keys: me.next(),
                touch: None,
            });
            m.advance(input).unwrap();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            // The frame read-out, timed on its own.
            let r0 = std::time::Instant::now();
            let picture = if share_on {
                let _ = m.frame_scaled_shared(&mut spare);
                None
            } else if gl_on {
                m.frame_scaled().map(|(_, f)| f)
            } else {
                m.frame()
            };
            readout.push(r0.elapsed().as_secs_f64() * 1000.0);
            if let (Some(im), Some(g)) = (&images, &gpu) {
                if im.share.failed() {
                    panic!("the driver turned the shared images down");
                }
                if let Some((slot, _)) = im.share.show() {
                    shown_frames += 1;
                    if let Some(dst) = &win_tex {
                        let mut enc = g.device.create_command_encoder(&Default::default());
                        enc.copy_texture_to_texture(
                            im.textures[slot].as_image_copy(),
                            dst.as_image_copy(),
                            wgpu::Extent3d { width: 512 * out_px, height: 192 * out_px, depth_or_array_layers: 1 },
                        );
                        g.queue.submit([enc.finish()]);
                    }
                    if let Some(buf) = &pic_buf {
                        let (w, h) = (512 * out_px, 192 * out_px);
                        let mut enc = g.device.create_command_encoder(&Default::default());
                        enc.copy_texture_to_buffer(
                            im.textures[slot].as_image_copy(),
                            wgpu::TexelCopyBufferInfo {
                                buffer: buf,
                                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
                            },
                            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                        );
                        g.queue.submit([enc.finish()]);
                        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
                        g.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
                        {
                            use std::hash::{Hash, Hasher};
                            let data = buf.slice(..).get_mapped_range();
                            let mut hh = std::collections::hash_map::DefaultHasher::new();
                            data[..].hash(&mut hh);
                            shared_hash = hh.finish();
                        }
                        buf.unmap();
                    }
                }
                let _ = g.device.poll(wgpu::PollType::Poll);
            }
            let depth = m.last_rollback_depth();
            pictures.push(match &picture {
                Some(p) => {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    p.hash(&mut h);
                    h.finish()
                }
                None => shared_hash,
            });
            rolled.push(depth > 0);
            let w = m.take_work();
            let present = w.drawn_present_us as f64 / 1000.0;
            let wait = w.drawn_gpu_wait_us as f64 / 1000.0;
            if w.steps == 1 && w.drawn_steps == 1 {
                s_step.push(w.step_us as f64 / 1000.0);
                s_present.push(present);
                s_wait.push(wait);
            }
            if depth == 3 {
                d3_present.push(present);
                d3_wait.push(wait);
            }
            if let Some(f) = ticklog.as_mut() {
                use std::io::Write as _;
                let _ = writeln!(f, "{lag} {depth} {} {} {} {} {:.0}", w.steps, w.step_us, w.drawn_present_us, w.drawn_gpu_wait_us, ms * 1000.0);
            }
            total.steps += w.steps;
            total.drawn_steps += w.drawn_steps;
            total.drawn_step_us += w.drawn_step_us;
            total.drawn_core_us += w.drawn_core_us;
            total.drawn_present_us += w.drawn_present_us;
            total.drawn_gpu_wait_us += w.drawn_gpu_wait_us;
            total.prep_steps += w.prep_steps;
            total.prep_step_us += w.prep_step_us;
            total.step_us += w.step_us;
            total.saves += w.saves;
            total.save_us += w.save_us;
            total.loads += w.loads;
            total.load_us += w.load_us;
            if ms > 16.7 {
                slow += 1;
            }
            by_depth.entry(depth).or_default().push(ms);
        }
        if let Some(prefix) = &pictures_prefix {
            let text: String = pictures.iter().map(|h| format!("{h:016x}\n")).collect();
            std::fs::write(format!("{prefix}{lag}.txt"), text).expect("RC_PICTURES");
        }
        if !share_on || pictures_prefix.is_some() {
            match &reference {
                None => reference = Some(pictures),
                Some(want) => {
                    let differ: Vec<usize> = (0..want.len().min(pictures.len())).filter(|&i| want[i] != pictures[i]).collect();
                    let on_rollback = differ.iter().filter(|&&i| rolled[i]).count();
                    println!(
                        "lag {lag}: picture differs from the first run's on {} of {} ticks, {on_rollback} of them rollback ticks",
                        differ.len(),
                        pictures.len(),
                    );
                }
            }
        }
        if share_on {
            println!("lag {lag}: shared frames shown {shown_frames} of {ticks} ticks");
        }
        println!(
            "lag {lag}: {ticks} ticks, {slow} over 16.7 ms; steps {} avg {:.2} ms; saves {} avg {:.2} ms; loads {} avg {:.2} ms",
            total.steps,
            total.step_us as f64 / 1000.0 / total.steps.max(1) as f64,
            total.saves,
            total.save_us as f64 / 1000.0 / total.saves.max(1) as f64,
            total.loads,
            total.load_us as f64 / 1000.0 / total.loads.max(1) as f64,
        );
        let undrawn = total.steps - total.drawn_steps;
        let shown = total.drawn_steps - total.prep_steps;
        println!(
            "  drawn steps {} avg {:.2} ms; undrawn (re-run) steps {} avg {:.2} ms; prep {} avg {:.2} ms; presented {} avg {:.2} ms",
            total.drawn_steps,
            total.drawn_step_us as f64 / 1000.0 / total.drawn_steps.max(1) as f64,
            undrawn,
            (total.step_us - total.drawn_step_us) as f64 / 1000.0 / undrawn.max(1) as f64,
            total.prep_steps,
            total.prep_step_us as f64 / 1000.0 / total.prep_steps.max(1) as f64,
            shown,
            (total.drawn_step_us - total.prep_step_us) as f64 / 1000.0 / shown.max(1) as f64
        );
        println!(
            "  per presented step: present {:.3} ms of which gpu wait {:.3} ms; core (both consoles summed, all drawn) {:.3} ms",
            total.drawn_present_us as f64 / 1000.0 / shown.max(1) as f64,
            total.drawn_gpu_wait_us as f64 / 1000.0 / shown.max(1) as f64,
            total.drawn_core_us as f64 / 1000.0 / total.drawn_steps.max(1) as f64,
        );
        let core: Vec<f64> = s_step.iter().zip(&s_present).map(|(s, p)| s - p).collect();
        println!(
            "  SPLIT single-step drawn ticks {}: step med {:.3} p95 {:.3} mean {:.3} | core med {:.3} mean {:.3} | present med {:.3} p95 {:.3} mean {:.3} | gpu_wait med {:.3} p95 {:.3} mean {:.3}",
            s_step.len(),
            pct(&mut s_step.clone(), 0.5),
            pct(&mut s_step.clone(), 0.95),
            mean(&s_step),
            pct(&mut core.clone(), 0.5),
            mean(&core),
            pct(&mut s_present.clone(), 0.5),
            pct(&mut s_present.clone(), 0.95),
            mean(&s_present),
            pct(&mut s_wait.clone(), 0.5),
            pct(&mut s_wait.clone(), 0.95),
            mean(&s_wait),
        );
        println!(
            "  D3 present med {:.3} mean {:.3}; gpu_wait med {:.3} p95 {:.3} mean {:.3}; readout (outside timing) med {:.3} mean {:.3} ms",
            pct(&mut d3_present.clone(), 0.5),
            mean(&d3_present),
            pct(&mut d3_wait.clone(), 0.5),
            pct(&mut d3_wait.clone(), 0.95),
            mean(&d3_wait),
            pct(&mut readout.clone(), 0.5),
            mean(&readout),
        );
        for (depth, mut v) in by_depth {
            let n = v.len();
            println!(
                "  depth {depth:2}: {n:5} ticks, advance median {:6.2} ms  p95 {:6.2}  max {:6.2}",
                pct(&mut v, 0.5),
                pct(&mut v, 0.95),
                pct(&mut v, 1.0)
            );
        }
        // The share goes before the match (its GL context imported them).
        m.set_display_share(None);
        drop(m);
        drop(images);
    }
}
