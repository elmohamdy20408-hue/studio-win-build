//! Draw the real built-in RGB invert card using the native shader compositor.
use concat_host::cards::{Card,Painter};
use concat_effects::Catalogue;
use concat_render::WgpuCompositor;
use std::path::Path;
fn main(){let cat=Catalogue::builtin();let p=cat.get("elmohamdy.rgb-invert").unwrap();let c=Card::of(cat,p,Path::new("/tmp")).unwrap();let gpu=WgpuCompositor::new().expect("compositor");let mut painter=Painter::new(gpu,Path::new("crates/concat-host/assets/card-still.jpg"),360,360).unwrap();painter.draw_to(&c,Path::new("crates/concat/cards/elmohamdy.rgb-invert.jpg")).unwrap();}
