//! Diagnostic for one machine: the same clip exported twice, once through the
//! GPU compositor and once through the CPU compositor pool, with what each
//! measured printed as it goes. Nothing here is proof on another machine.
//!
//!     windows_export_qa.exe <clip> <output folder> [seconds]
use concat_export::{ClipKind, ExportClip, ExportRequest, Reporter};
use concat_project::model::ColorSpace;
use concat_render::WgpuCompositor;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let input = PathBuf::from(args.next().expect("a clip to export"));
    let dir = PathBuf::from(args.next().expect("an output folder"));
    let seconds: f64 = args
        .next()
        .and_then(|value| value.to_string_lossy().parse().ok())
        .unwrap_or(45.0);
    std::fs::create_dir_all(&dir).expect("create the output folder");

    let info = concat_media::probe(&input).expect("probe the clip");
    let video = info.require_video().expect("a video stream");
    let (width, height) = (video.width, video.height);
    let rate = video.frame_rate;
    let (num, den) = (rate.fps().numerator(), rate.fps().denominator());
    let seconds = video
        .duration
        .map(|length| seconds.min(length.as_f64()))
        .unwrap_or(seconds);
    println!("clip {width}x{height} at {num}/{den}, exporting {seconds:.3} s");

    let mut clips = Vec::new();
    let mut clip = ExportClip::blank(ClipKind::Video, 0.0, seconds, 0);
    clip.path = input.to_string_lossy().into_owned();
    clip.source_start = 0.0;
    clip.media_width = Some(width);
    clip.media_height = Some(height);
    clip.media_duration = Some(seconds);
    clip.has_audio = Some(true);
    clips.push(clip);

    for mode in ["gpu", "cpu"] {
        let output = dir.join(format!("{mode}.mp4"));
        let request = ExportRequest {
            ducking: Default::default(),
            cover_at: Default::default(),
            output: output.to_string_lossy().into_owned(),
            width,
            height,
            rate_num: num,
            rate_den: den,
            crf: 18,
            preset: "fast".into(),
            codec: concat_media::VideoCodec::H264,
            ten_bit: false,
            rate_mode: concat_media::RateMode::Vbr,
            bitrate_kbps: 0,
            color_range: concat_media::ColorRange::Limited,
            color_space: ColorSpace::Sdr,
            hdr: false,
            effect_time_offset: 0.0,
            canvas: [0, 0, 0, 255],
            clips: clips.clone(),
        };
        // The CPU pool is what CONCAT_GPU=software asks the exporter for; the
        // GPU run asks the machine for its own device first.
        let compositor = if mode == "cpu" {
            unsafe { std::env::set_var("CONCAT_GPU", "software") };
            None
        } else {
            match WgpuCompositor::new() {
                Some(gpu) => {
                    let adapter = gpu.adapter_info();
                    println!(
                        "MODE {mode} ADAPTER {} {:?} {:?}",
                        adapter.name, adapter.device_type, adapter.backend
                    );
                    // A software rasteriser is not the card this was asked
                    // about, and on the runner it loses the device at the
                    // first frame: nothing to compare, so nothing is drawn.
                    if adapter.device_type == concat_render::wgpu::DeviceType::Cpu {
                        println!("MODE {mode} SKIPPED the machine offers no graphics card");
                        continue;
                    }
                    Some(gpu)
                }
                None => {
                    println!("MODE {mode} ADAPTER none");
                    None
                }
            }
        };
        let mut progress = |_frame: i64, _total: i64, _stage: &'static str| {};
        let started = Instant::now();
        let outcome = concat_export::render_on(
            &request,
            compositor,
            Reporter {
                progress: &mut progress,
                cancel: &AtomicBool::new(false),
            },
        );
        let taken = started.elapsed().as_secs_f64();
        match outcome {
            Ok(summary) => println!("MODE {mode} {taken:.3} s {summary}"),
            Err(error) => {
                println!("MODE {mode} FAILED {error}");
                std::process::exit(1);
            }
        }
    }
}
