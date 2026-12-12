//! Private collected-project-footage diagnostic. External decode, no GUI claim.
use std::{fs,io::Write};
use tiny_skia::{Pixmap,PixmapPaint,Transform};
use concat_text::{elmohamdy_rgb_strip as rgb,elmohamdy_neon_title as neon,elmohamdy_word_box as word,elmohamdy_broll_card as card,elmohamdy_character_v3 as v3,elmohamdy_character_muscular as muscular};
fn text(
    fonts: &concat_text::Fonts,
    s: &str,
    w: u32,
    h: u32,
    size: f64,
) -> concat_text::RenderedFrame {
    concat_text::render_frame(
        fonts,
        &concat_text::TitleStyle {
            content: s.into(),
            font_family: "Noto Sans Arabic UI".into(),
            font_size: size,
            font_weight: 800.,
            italic: false,
            underline: false,
            strikethrough: false,
            color: "#ffffff".into(),
            align: concat_text::Align::Center,
            stroke_width: 0.,
            stroke_color: "#000000".into(),
            shadow: false,
            background: String::new(),
            background_radius: 0.,
            background_padding_x: 0.,
            background_padding_y: 0.,
            line_height: 1.4,
            tracking: 0.,
            max_width: 0.,
            max_height: 0.,
            runs: vec![],
        },
        w,
        h,
    )
    .unwrap()
}
fn pix(f: &concat_text::RenderedFrame) -> tiny_skia::Pixmap {
    let mut p = tiny_skia::Pixmap::new(f.width, f.height).unwrap();
    for (a, b) in f.rgba.chunks_exact(4).zip(p.pixels_mut()) {
        let al = a[3];
        *b = tiny_skia::PremultipliedColorU8::from_rgba(
            (a[0] as u16 * al as u16 / 255) as u8,
            (a[1] as u16 * al as u16 / 255) as u8,
            (a[2] as u16 * al as u16 / 255) as u8,
            al,
        )
        .unwrap();
    }
    p
}

fn draw(dst:&mut Pixmap,src:&Pixmap,x:f32,y:f32,scale:f32) {
 dst.draw_pixmap(0,0,src.as_ref(),&PixmapPaint::default(),Transform::from_scale(scale,scale).post_translate(x,y),None);
}
fn canvas()->Pixmap { let mut p=Pixmap::new(540,960).unwrap();p.fill(tiny_skia::Color::from_rgba8(12,21,29,255));p }
fn main() {
 let dir=std::env::args().nth(1).expect("directory with a.rgba and b.rgba");
 let fonts=concat_text::Fonts::bundled();
 let title=text(&fonts,"اصنع الفرق اليوم",540,160,0.24);let plain=pix(&title);
 let boxes:Vec<_>=title.words.iter().map(|b|word::BoxRect{x:b.x,y:b.y,width:b.width,height:b.height}).collect();assert_eq!(boxes.len(),3);
 let glow=neon::neon(&plain,[75,241,205],6,None).unwrap();
 let card_title=pix(&text(&fonts,"01",600,220,0.6));
 for source in ["b"] {
  let bytes=fs::read(format!("{dir}/{source}.rgba")).unwrap();assert_eq!(bytes.len(),48*540*960*4);
  let mut baseline=fs::File::create(format!("{dir}/{source}-baseline.rgba")).unwrap();
  let mut files:Vec<_>=["rgb","neon","word","card","v3","muscular"].iter().map(|n|fs::File::create(format!("{dir}/{source}-{n}.rgba")).unwrap()).collect();
  for i in 0..48 {
   // The source is opaque decoded footage, so premultiplied and straight agree.
   let media=Pixmap::from_vec(bytes[i*540*960*4..(i+1)*540*960*4].to_vec(),tiny_skia::IntSize::from_wh(540,960).unwrap()).unwrap();
   let mut base=canvas();draw(&mut base,&media,67.5,30.,0.75);baseline.write_all(base.data()).unwrap();
   let shifted=rgb::displace(&plain,&[rgb::Strip{y:65,height:8,shift:if i%12<3 {9}else{0}}],if i%12<3 {2}else{0}).unwrap();
   let boxed=word::highlight(&plain,&boxes,Some(i/16),6).unwrap();
   for (idx,overlay) in [&shifted,&glow,&boxed].iter().enumerate() {
    let mut out=base.clone();draw(&mut out,overlay,0.,780.,1.);files[idx].write_all(out.data()).unwrap();
    if i==24 {out.save_png(format!("{dir}/{source}-{}.png",["rgb","neon","word"][idx])).unwrap();}
   }
   // Pre-fit the complete source inside the card's slot, preventing implicit crop.
   let mut slot=Pixmap::new(600,750).unwrap();slot.fill(tiny_skia::Color::BLACK);draw(&mut slot,&media,89.0625,0.,750./960.);
   let composed=card::compose(&slot,&card_title).unwrap();let mut out=canvas();draw(&mut out,&composed,0.,100.,540./960.);files[3].write_all(out.data()).unwrap();
   if i==24 {out.save_png(format!("{dir}/{source}-card.png")).unwrap();}
   let a=v3::render(if i<24 {v3::Pose::Relaxed}else{v3::Pose::Explain},180).unwrap();
   let b=muscular::render(if i<24 {muscular::Pose::Relaxed}else{muscular::Pose::Explain},180).unwrap();
   for (idx,char) in [&a,&b].iter().enumerate(){let mut out=base.clone();draw(&mut out,char,180.,770.,1.);files[4+idx].write_all(out.data()).unwrap();if i==24 {out.save_png(format!("{dir}/{source}-{}.png",["v3","muscular"][idx])).unwrap();}}
  }
 }
 println!("288 native module frames plus 48 baselines; supplied gym clip first 2 seconds; 540x960/24 proxy; no audio or GUI claim");
}
