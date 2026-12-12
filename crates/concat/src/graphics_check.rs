// SPDX-License-Identifier: AGPL-3.0-or-later
//! Test the Windows hardware route in a child before giving it the editor.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use concat_core::{frame::Frame, time::{FrameRate, Rational}};
use concat_media::{DecodeOptions, Decoder, EncodeOptions, Encoder, FrameSink, FrameSource, HwPolicy};
use concat_render::{Compositor, CpuCompositor, FramePlan, PlannedLayer, WgpuCompositor};

pub fn choose() {
    if std::env::var_os("CONCAT_GPU").is_some() { return; }
    if let Err(why) = check() {
        log::warn!("graphics startup: {why}; using CPU preview and export");
        // This runs at the binary's entry point before the editor and its
        // workers start, as does the existing safe-graphics preference.
        unsafe { std::env::set_var("CONCAT_GPU", "software") };
    }
}

fn check() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let metadata = exe.metadata().map_err(|e| e.to_string())?;
    let build = format!("v1 {:?} {} {:?}", exe, metadata.len(), metadata.modified());
    let cache = concat_host::AppDirs::locate()?.data.join("graphics-self-test-v1");
    if let Ok(text) = std::fs::read_to_string(&cache) {
        if let Some(result) = text.strip_prefix(&format!("{build}\n")) {
            return if result == "ok" { Ok(()) } else { Err(result.to_owned()) };
        }
    }
    std::fs::create_dir_all(cache.parent().expect("cache parent")).map_err(|e| e.to_string())?;
    // Persist the safe choice first. If the parent is interrupted, the next
    // launch uses CPU rather than starting the same uncertain driver again.
    std::fs::write(&cache, format!("{build}\nself-test interrupted")).map_err(|e| e.to_string())?;
    let result = child_test(&exe);
    let label = result.as_ref().map_or_else(|why| why.as_str(), |_| "ok");
    std::fs::write(&cache, format!("{build}\n{label}")).map_err(|e| e.to_string())?;
    if result.is_ok() { log::info!("graphics startup: hardware export self-test passed"); }
    result
}

fn child_test(exe: &Path) -> Result<(), String> {
    let mut child = Command::new(exe).arg("--graphics-self-test")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|e| format!("could not start hardware self-test: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return if status.success() { Ok(()) } else { Err(format!("hardware export self-test did not pass ({status})")) };
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("hardware export self-test timed out".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

pub fn probe() -> i32 {
    let dir = match unique_probe_dir() { Ok(dir) => dir, Err(_) => return 2 };
    let result = run_probe(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    if result.is_ok() { 0 } else { 2 }
}

fn unique_probe_dir() -> std::io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("studio-graphics-check-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&dir)?;
    Ok(dir)
}

fn run_probe(dir: &Path) -> Result<(), String> {
    let mut gpu = WgpuCompositor::new().ok_or("no render device")?;
    if !matches!(gpu.adapter_info().device_type, concat_render::wgpu::DeviceType::IntegratedGpu | concat_render::wgpu::DeviceType::DiscreteGpu) {
        return Err("no hardware graphics device".into());
    }
    let gpu_file = dir.join("hardware.mp4");
    let cpu_file = dir.join("software.mp4");
    write_probe(&gpu_file, &mut gpu)?;
    write_probe(&cpu_file, &mut CpuCompositor)?;
    compare_decoded(&gpu_file, &cpu_file)
}

const SIDE: u32 = 96;
const FRAMES: i64 = 30;

fn write_probe(path: &Path, compositor: &mut dyn Compositor) -> Result<(), String> {
    let rate = FrameRate::THIRTY;
    // Same encoder for both files: this gates the renderer rather than
    // rejecting harmless differences in compression between hardware codecs.
    let options = EncodeOptions { hardware: false, software_only: true, ..EncodeOptions::default() };
    let mut encoder = Encoder::create(path, SIDE, SIDE, rate, &options).map_err(|e| e.to_string())?;
    for index in 0..FRAMES {
        let mut pixels = Frame::black(SIDE, SIDE);
        for (i, px) in pixels.pixels_mut().chunks_exact_mut(4).enumerate() {
            let x = i as u32 % SIDE;
            let y = i as u32 / SIDE;
            px.copy_from_slice(&[if x < 48 { 224 } else { 24 }, if y < 48 { 200 } else { 40 }, (index * 7) as u8, 255]);
        }
        let plan = FramePlan {
            time: Rational::new(index, 30), width: SIDE, height: SIDE, canvas: [0, 0, 0, 255],
            layers: vec![PlannedLayer::picture(concat_render::detached_clip(), std::sync::Arc::new(pixels))],
            treatments: Vec::new(), output: concat_core::frame::Signal::Sdr,
        };
        let frame = compositor.render(&plan);
        if compositor.lost() { return Err("graphics device lost in self-test".into()); }
        encoder.write_frame(&frame).map_err(|e| e.to_string())?;
    }
    encoder.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn compare_decoded(a: &Path, b: &Path) -> Result<(), String> {
    let options = DecodeOptions { hardware: HwPolicy::Software, ..DecodeOptions::default() };
    let mut hardware = Decoder::open(a, &options).map_err(|e| e.to_string())?;
    let mut software = Decoder::open(b, &options).map_err(|e| e.to_string())?;
    for _ in 0..FRAMES {
        let hw = hardware.next_frame().map_err(|e| e.to_string())?.ok_or("hardware clip too short")?;
        let sw = software.next_frame().map_err(|e| e.to_string())?.ok_or("software clip too short")?;
        if hw.pixels() != sw.pixels() { return Err("decoded graphics and CPU frames differ".into()); }
    }
    if hardware.next_frame().map_err(|e| e.to_string())?.is_some() || software.next_frame().map_err(|e| e.to_string())?.is_some() {
        return Err("graphics self-test returned the wrong frame count".into());
    }
    Ok(())
}
