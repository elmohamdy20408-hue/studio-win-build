//! Native phrase diagnostic. No shared library edits are required to run it.
pub use concat_text::{Fonts, RenderedFrame, TitleRun, TitleStyle, Error, Align, render_frame};
use concat_text::elmohamdy_phrase;
use elmohamdy_phrase::{CueTiming,Keyword,PreparedPhrase};
fn main() {
    let out=std::env::args().nth(1).unwrap_or_else(||"/tmp/elmohamdy-phrase-output".into());
    std::fs::create_dir_all(&out).unwrap();
    let f=Fonts::new();
    for (name,w,h,text,range) in [
        ("portrait",720,1280,"ركز على التحكم",8..14),
        ("landscape",1280,720,"خطوة 2: ركز على التحكم",16..22),
        ("diacritics",720,1280,"رَكِّزْ على الحركة",12..18),
        ("mixed",1280,720,"ركز على التحكم\nPractice 2 ببطء",8..14),
    ] {
        let style=TitleStyle { content:text.into(),font_family:"Noto Sans Arabic UI".into(),font_size:0.075,font_weight:700.0,italic:false,underline:false,strikethrough:false,color:"#ffffff".into(),align:Align::Center,stroke_width:0.003,stroke_color:"#000000".into(),shadow:false,background:String::new(),background_radius:0.0,background_padding_x:0.0,background_padding_y:0.0,line_height:1.4,tracking:0.0,max_width:0.85,max_height:0.0,runs:vec![] };
        let p=PreparedPhrase::new(&f,&style,&[Keyword{characters:range,color:"#ffd24a".into()}],CueTiming::new(0,10,70,80).unwrap(),w,h).unwrap();
        let s=p.sample(30).unwrap();
        // Native frames use straight alpha; tiny-skia's PNG writer expects
        // a premultiplied pixmap and unpremultiplies it while encoding.
        let mut pixels = s.frame.rgba.clone();
        for p in pixels.chunks_exact_mut(4) {
            for channel in 0..3 { p[channel] = ((u16::from(p[channel]) * u16::from(p[3]) + 127) / 255) as u8; }
        }
        let pixmap = tiny_skia::Pixmap::from_vec(pixels, tiny_skia::IntSize::from_wh(s.frame.width, s.frame.height).unwrap()).unwrap();
        pixmap.save_png(format!("{out}/{name}.png")).unwrap();
        println!("{name}: {}x{}, {:?}, motion {}",s.frame.width,s.frame.height,s.phase,s.motion_amount);
    }
}
