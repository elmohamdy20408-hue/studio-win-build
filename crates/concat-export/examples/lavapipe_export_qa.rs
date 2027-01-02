//! Diagnostic: exercise a shipped shader and a shipped transition through
//! the timeline exporter on Linux Mesa software Vulkan. Not Windows proof.
use concat_core::frame::Frame;
use concat_core::time::FrameRate;
use concat_export::{ClipKind, ExportClip, ExportRequest, Reporter, TransitionSpec};
use concat_media::{EncodeOptions, Encoder, FrameSink};
use concat_project::model::AppliedFilter;
use concat_render::{WgpuCompositor, wgpu};
use std::{path::Path, sync::atomic::AtomicBool};

fn main() {
    let arg = std::env::args_os().nth(1).expect("output folder");
    let dir = Path::new(&arg);
    std::fs::create_dir_all(dir).expect("create output");
    let mut clips = Vec::new();
    for (index, (name, color)) in [("red", [220, 30, 30, 255]), ("green", [30, 220, 30, 255])].into_iter().enumerate() {
        let path = dir.join(format!("{name}.mp4"));
        let options = EncodeOptions { hardware: false, software_only: true, ..Default::default() };
        let mut encoder = Encoder::create(&path, 96, 96, FrameRate::THIRTY, &options).expect("OpenH264 fixture");
        let mut frame = Frame::black(96, 96);
        frame.fill(color);
        for _ in 0..90 { encoder.write_frame(&frame).expect("write fixture frame"); }
        encoder.finish().expect("finish fixture");
        let mut clip = ExportClip::blank(ClipKind::Video, index as f64, 1.0, 0);
        clip.path = path.to_string_lossy().into_owned();
        clip.source_start = 0.5;
        clip.media_width = Some(96);
        clip.media_height = Some(96);
        clip.media_duration = Some(3.0);
        clip.has_audio = Some(false);
        clips.push(clip);
    }
    let output = dir.join("vulkan-effects.mp4");
    let export = |clips| {
        let gpu = WgpuCompositor::software().expect("Mesa CPU adapter");
        let adapter = gpu.adapter_info();
        assert_eq!(adapter.backend, wgpu::Backend::Vulkan);
        assert_eq!(adapter.device_type, wgpu::DeviceType::Cpu);
        println!("DIAGNOSTIC ADAPTER: {} {:?} {:?}", adapter.name, adapter.device_type, adapter.backend);
        let request = ExportRequest {
            ducking: Default::default(),
            cover_at: Default::default(),
            output: output.to_string_lossy().into_owned(), width: 96, height: 96,
            rate_num: 30, rate_den: 1, crf: 19, preset: "fast".into(),
            codec: concat_media::VideoCodec::H264, ten_bit: false,
            rate_mode: concat_media::RateMode::Vbr, bitrate_kbps: 0,
            color_range: concat_media::ColorRange::Limited,
            color_space: concat_project::model::ColorSpace::Sdr,
            hdr: false, effect_time_offset: 0.0, canvas: [0, 0, 0, 255], clips,
        };
        let mut progress = |_, _, _| {};
        concat_export::render_on(&request, Some(gpu), Reporter { progress: &mut progress, cancel: &AtomicBool::new(false) }).expect("timeline export");
    };
    export(clips.clone());
    std::fs::rename(&output, dir.join("baseline.mp4")).expect("retain baseline");
    clips[0].effects.push(AppliedFilter::new("concat.mono"));
    clips[1].transition = Some(TransitionSpec { kind: "concat.push".to_owned(), duration: 0.6, params: Default::default() });
    export(clips);
}
