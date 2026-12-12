use concat_text::{Fonts,TitleStyle,Align};
fn main(){
 let root=std::path::Path::new("/home/sandbox/.config/app.concat.editor/fonts");let mut fonts=Fonts::bundled();let mut count=0;
 for path in std::fs::read_dir(root).unwrap(){let p=path.unwrap().path();assert!(fonts.add_file(&p),"{}",p.display());count+=1;}
 let families=fonts.families();std::fs::write("/code/research/fonts-20261123-1718/studio-native-families1950.txt",families.join("\n")).unwrap();
 let style=TitleStyle{content:"الاستوديو العربي ١٢٣".into(),font_family:"Insan".into(),font_size:0.12,font_weight:700.,italic:false,underline:false,strikethrough:false,color:"#edbd54".into(),align:Align::Center,stroke_width:0.,stroke_color:"#000000".into(),shadow:false,background:String::new(),background_radius:0.0135,background_padding_x:0.0315,background_padding_y:0.018,line_height:1.2,tracking:0.,max_width:0.,max_height:0.,runs:vec![]};
 let image=concat_text::render(&fonts,&style,960,540).unwrap();
 println!("registered {} files; {} families; rendered {}x{}",count,families.len(),image.width,image.height);
 std::fs::write("/downloads/studio-native-font-qa1950.png",&image.png).unwrap();
}
