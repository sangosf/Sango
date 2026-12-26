//! Checks the shared display images end to end, headless: a recorded
//! match played twice side by side with an OpenGL display renderer on
//! seat 0, one console drawing into Vulkan images shared with a wgpu
//! device (as the window does), the other reading its frames back. Every
//! shared frame is copied out and compared with the read-back ones.
//!
//! Usage: display_share_check <replay.sangoreplay>:<rom> [--from N] [--ticks N] [--scale N] [--compute]

#[path = "../src/platform/video/gpu_share.rs"]
mod gpu_share;

use std::sync::Arc;

use sango_match::{DisplayRenderer, DisplayRendererKind as K};

fn game_of(family: &str, variant: u32) -> &'static sango_gamesupport::Game {
    sango_library::game::FAMILIES
        .iter()
        .find(|f| f.id == family)
        .unwrap()
        .games
        .iter()
        .find(|g| g.variant == variant as u8)
        .unwrap()
}

fn read_texture(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, w: u32, h: u32) -> Vec<u8> {
    let row = w * 4;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let out = slice.get_mapped_range().to_vec();
    out
}

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (replay_path, rom_path) = args[0].rsplit_once(':').expect("replay:rom");
    let flag = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let from: u32 = flag("--from").map(|v| v.parse().unwrap()).unwrap_or(1500);
    let ticks: u32 = flag("--ticks").map(|v| v.parse().unwrap()).unwrap_or(300);
    let scale: u8 = flag("--scale").map(|v| v.parse().unwrap()).unwrap_or(2);
    let kind = if args.iter().any(|a| a == "--compute") { K::OpenGlCompute } else { K::OpenGl };

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
    let adapter = futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("vulkan adapter");
    println!("adapter: {:?}", adapter.get_info().name);
    let (device, queue) = futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();

    let replay = Arc::new(sango_replay::Replay::decode(&std::fs::read(replay_path).unwrap()[..]).unwrap());
    let games = [0u8, 1].map(|p| {
        let gi = replay.metadata.side(p).and_then(|s| s.game_info.as_ref()).unwrap();
        game_of(&gi.rom_family, gi.rom_variant)
    });
    let rom = std::fs::read(rom_path).unwrap();
    let open = || {
        let e = sango_session::replay::EngineReplay::new(games, [rom.clone(), rom.clone()], &replay).unwrap();
        e.backend.open_replay(e.config).unwrap().playback().unwrap()
    };
    let mut a = open();
    let mut b = open();
    while a.cursor() < from {
        a.step_bare();
        b.step_bare();
    }
    let renderer = DisplayRenderer { kind, scale, ..DisplayRenderer::default() };
    for pb in [&mut a, &mut b] {
        pb.set_seat_render(1, false);
        assert!(pb.set_display_renderer(0, renderer, (512, 192)), "renderer not available");
    }
    let (w, h) = (512 * scale as u32, 192 * scale as u32);
    if args.iter().any(|a| a == "--resize") {
        let make = || gpu_share::SharedImages::new(&device, &queue, w, h, wgpu::TextureFormat::Rgba8Unorm).expect("shared images");
        let mut spare = Vec::new();
        for i in 0..ticks {
            let images = make();
            let share = images.share.clone();
            a.set_display_share(0, Some(images.share.clone()));
            drop(images);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            a.step_bare();
            let _ = a.frame_scaled_shared(0, &mut spare);
            assert!(!share.failed(), "set {i}: the driver turned the images down");
        }
        a.set_display_share(0, None);
        println!("{ticks} sets of images dropped by the window before the console imported them: no crash");
        return;
    }
    let images = gpu_share::SharedImages::new(&device, &queue, w, h, wgpu::TextureFormat::Rgba8Unorm).expect("shared images");
    a.set_display_share(0, Some(images.share.clone()));

    let mut spare = Vec::new();
    let hash = |px: &[u8]| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        px.hash(&mut h);
        h.finish()
    };
    // Every distinct read-back frame in order, and every shared frame.
    let mut read_back: Vec<u64> = Vec::new();
    let mut last_rb: Option<Arc<Vec<u8>>> = None;
    let mut shown: Vec<u64> = Vec::new();
    let (mut repeats, mut skipped) = (0, 0);
    let mut last_number = None;
    for _ in 0..ticks {
        a.step_bare();
        b.step_bare();
        let _ = a.frame_scaled_shared(0, &mut spare);
        if let Some((_, px)) = b.frame_scaled_shared(0, &mut spare) {
            if last_rb.as_ref().is_none_or(|l| !Arc::ptr_eq(l, &px)) {
                read_back.push(hash(&px));
                last_rb = Some(px);
            }
        }
        if images.share.failed() {
            println!("the driver turned the images down");
            return;
        }
        let Some((slot, number)) = images.share.show() else { continue };
        if let Some(prev) = last_number {
            if number == prev {
                repeats += 1;
                continue;
            } else if number > prev + 1 {
                skipped += 1;
            }
        }
        last_number = Some(number);
        let pixels = read_texture(&device, &queue, &images.textures[slot], w, h);
        shown.push(hash(&pixels));
    }
    let found = shown.iter().filter(|h| read_back.contains(h)).count();
    // In order: the shared frames, as a subsequence of the read-back ones.
    let mut at = 0;
    let mut in_order = 0;
    for h in &shown {
        if let Some(p) = read_back[at..].iter().position(|r| r == h) {
            at += p + 1;
            in_order += 1;
        }
    }
    println!(
        "{ticks} ticks: {} shared frames, {} read-back frames; shared frames found among the read-back ones {found}, in the same order {in_order}; frame numbers repeated {repeats}, skipped {skipped}",
        shown.len(),
        read_back.len()
    );
}
