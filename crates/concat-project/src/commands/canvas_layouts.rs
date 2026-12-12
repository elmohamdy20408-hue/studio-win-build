// SPDX-License-Identifier: AGPL-3.0-or-later
// Layout geometry adapted from Canvix (https://github.com/mir-ashiq/canvix),
// MIT License, Copyright (c) 2026 Ashiq Hussain Mir. Only shapes, positions,
// sizes and colours are kept. The sample words, emoji and clip-art are not.
// 1280x720 pixel space. Kinds: 0 rectangle, 1 ellipse, 2 triangle.
// Text align: 0 left, 1 centre, 2 right.

pub(super) enum E {
    S { kind: u8, x: f64, y: f64, w: f64, h: f64, fill: &'static str, radius: f64 },
    L { x: f64, y: f64, w: f64, h: f64, color: &'static str, thick: f64 },
    T { slot: usize, x: f64, y: f64, w: f64, h: f64, size: f64, color: &'static str, bold: bool, italic: bool, align: u8, hint: &'static str },
}

pub(super) struct Layout {
    pub slug: &'static str,
    pub bg: &'static str,
    pub slots: usize,
    pub els: &'static [E],
}

pub(super) const LAYOUTS: &[Layout] = &[
    Layout{slug:"yt-gaming-thumb",bg:"#0F172A",slots:5,els:&[
        E::S{kind:0,x:640.0,y:0.0,w:640.0,h:720.0,fill:"#1D4ED8",radius:0.0},
        E::L{x:640.0,y:60.0,w:0.0,h:600.0,color:"#FFFFFF",thick:8.0},
        E::T{slot:0,x:60.0,y:150.0,w:520.0,h:100.0,size:90.0,color:"#FFFFFF",bold:false,italic:false,align:0,hint:"line 1"},
        E::T{slot:1,x:60.0,y:260.0,w:520.0,h:100.0,size:90.0,color:"#FACC15",bold:false,italic:false,align:0,hint:"line 2"},
        E::T{slot:2,x:60.0,y:380.0,w:520.0,h:60.0,size:52.0,color:"#FCA5A5",bold:false,italic:false,align:0,hint:"line 3"},
        E::T{slot:3,x:60.0,y:480.0,w:520.0,h:120.0,size:27.0,color:"#CBD5E1",bold:true,italic:false,align:0,hint:"line 4"},
        E::T{slot:4,x:740.0,y:420.0,w:480.0,h:130.0,size:72.0,color:"#FFFFFF",bold:false,italic:false,align:1,hint:"line 5"}
    ]},
    Layout{slug:"yt-tech-review",bg:"#FFFFFF",slots:5,els:&[
        E::S{kind:0,x:0.0,y:0.0,w:620.0,h:720.0,fill:"#F8FAFC",radius:0.0},
        E::S{kind:0,x:120.0,y:130.0,w:380.0,h:460.0,fill:"#1E293B",radius:40.0},
        E::S{kind:0,x:150.0,y:170.0,w:320.0,h:340.0,fill:"#0EA5E9",radius:24.0},
        E::S{kind:1,x:255.0,y:280.0,w:110.0,h:110.0,fill:"#334155",radius:0.0},
        E::S{kind:0,x:150.0,y:540.0,w:320.0,h:26.0,fill:"#334155",radius:13.0},
        E::T{slot:0,x:700.0,y:120.0,w:520.0,h:60.0,size:30.0,color:"#0EA5E9",bold:true,italic:false,align:0,hint:"line 1"},
        E::T{slot:1,x:695.0,y:190.0,w:560.0,h:130.0,size:84.0,color:"#0F172A",bold:true,italic:false,align:0,hint:"line 2"},
        E::T{slot:2,x:695.0,y:305.0,w:560.0,h:130.0,size:84.0,color:"#0EA5E9",bold:true,italic:false,align:0,hint:"line 3"},
        E::L{x:700.0,y:470.0,w:120.0,h:0.0,color:"#0EA5E9",thick:6.0},
        E::T{slot:3,x:700.0,y:500.0,w:520.0,h:60.0,size:29.0,color:"#475569",bold:false,italic:false,align:0,hint:"line 4"},
        E::S{kind:0,x:700.0,y:580.0,w:480.0,h:80.0,fill:"#0F172A",radius:40.0},
        E::T{slot:4,x:720.0,y:602.0,w:440.0,h:45.0,size:27.0,color:"#FFFFFF",bold:true,italic:false,align:1,hint:"line 5"}
    ]},
    Layout{slug:"yt-vlog-thumb",bg:"#FDF2F8",slots:5,els:&[
        E::S{kind:1,x:780.0,y:60.0,w:440.0,h:440.0,fill:"#FFFFFF",radius:0.0},
        E::S{kind:0,x:70.0,y:170.0,w:660.0,h:100.0,fill:"#FB7185",radius:50.0},
        E::T{slot:0,x:100.0,y:195.0,w:600.0,h:60.0,size:48.0,color:"#FFFFFF",bold:true,italic:false,align:1,hint:"line 1"},
        E::T{slot:1,x:70.0,y:310.0,w:660.0,h:140.0,size:100.0,color:"#4C1D95",bold:true,italic:false,align:0,hint:"line 2"},
        E::T{slot:2,x:70.0,y:430.0,w:660.0,h:140.0,size:100.0,color:"#BE185D",bold:true,italic:false,align:0,hint:"line 3"},
        E::T{slot:3,x:70.0,y:610.0,w:660.0,h:45.0,size:26.0,color:"#6D28D9",bold:true,italic:false,align:0,hint:"line 4"},
        E::S{kind:0,x:0.0,y:660.0,w:1280.0,h:60.0,fill:"#4C1D95",radius:0.0},
        E::T{slot:4,x:40.0,y:675.0,w:500.0,h:35.0,size:20.0,color:"#E9D5FF",bold:false,italic:false,align:0,hint:"line 5"}
    ]},
    Layout{slug:"yt-tutorial-thumb",bg:"#F0FDF4",slots:7,els:&[
        E::T{slot:0,x:70.0,y:90.0,w:700.0,h:60.0,size:27.0,color:"#16A34A",bold:true,italic:false,align:0,hint:"line 1"},
        E::T{slot:1,x:65.0,y:160.0,w:760.0,h:130.0,size:80.0,color:"#052E16",bold:true,italic:false,align:0,hint:"line 2"},
        E::T{slot:2,x:65.0,y:280.0,w:760.0,h:130.0,size:80.0,color:"#16A34A",bold:true,italic:false,align:0,hint:"line 3"},
        E::S{kind:0,x:70.0,y:460.0,w:200.0,h:90.0,fill:"#052E16",radius:45.0},
        E::T{slot:3,x:90.0,y:483.0,w:160.0,h:50.0,size:30.0,color:"#FFFFFF",bold:true,italic:false,align:1,hint:"line 4"},
        E::S{kind:0,x:300.0,y:460.0,w:200.0,h:90.0,fill:"#16A34A",radius:45.0},
        E::T{slot:4,x:320.0,y:483.0,w:160.0,h:50.0,size:30.0,color:"#FFFFFF",bold:true,italic:false,align:1,hint:"line 5"},
        E::S{kind:0,x:530.0,y:460.0,w:200.0,h:90.0,fill:"#052E16",radius:45.0},
        E::T{slot:5,x:550.0,y:483.0,w:160.0,h:50.0,size:30.0,color:"#FFFFFF",bold:true,italic:false,align:1,hint:"line 6"},
        E::T{slot:6,x:70.0,y:610.0,w:700.0,h:45.0,size:29.0,color:"#166534",bold:false,italic:true,align:0,hint:"line 7"},
        E::S{kind:0,x:860.0,y:100.0,w:360.0,h:500.0,fill:"#FFFFFF",radius:28.0},
        E::S{kind:1,x:920.0,y:180.0,w:240.0,h:200.0,fill:"#DCFCE7",radius:0.0},
        E::S{kind:2,x:960.0,y:380.0,w:160.0,h:140.0,fill:"#BBF7D0",radius:0.0},
        E::L{x:920.0,y:540.0,w:240.0,h:0.0,color:"#86EFAC",thick:8.0}
    ]},
    Layout{slug:"yt-podcast-thumb",bg:"#18181B",slots:4,els:&[
        E::S{kind:1,x:120.0,y:130.0,w:420.0,h:420.0,fill:"#27272A",radius:0.0},
        E::S{kind:1,x:155.0,y:165.0,w:350.0,h:350.0,fill:"#3F3F46",radius:0.0},
        E::T{slot:0,x:620.0,y:110.0,w:580.0,h:60.0,size:24.0,color:"#F59E0B",bold:true,italic:false,align:0,hint:"line 1"},
        E::T{slot:1,x:615.0,y:180.0,w:620.0,h:200.0,size:72.0,color:"#FFFFFF",bold:true,italic:false,align:0,hint:"line 2"},
        E::L{x:620.0,y:430.0,w:120.0,h:0.0,color:"#F59E0B",thick:5.0},
        E::T{slot:2,x:620.0,y:460.0,w:580.0,h:55.0,size:29.0,color:"#A1A1AA",bold:false,italic:false,align:0,hint:"line 3"},
        E::S{kind:0,x:620.0,y:540.0,w:420.0,h:90.0,fill:"#F59E0B",radius:12.0},
        E::T{slot:3,x:640.0,y:565.0,w:380.0,h:50.0,size:28.0,color:"#18181B",bold:true,italic:false,align:1,hint:"line 4"}
    ]},
    Layout{slug:"yt-fitness-thumb",bg:"#0C0A09",slots:7,els:&[
        E::S{kind:0,x:0.0,y:0.0,w:1280.0,h:130.0,fill:"#F97316",radius:0.0},
        E::T{slot:0,x:60.0,y:30.0,w:1160.0,h:75.0,size:56.0,color:"#0C0A09",bold:false,italic:false,align:1,hint:"line 1"},
        E::T{slot:1,x:60.0,y:190.0,w:620.0,h:140.0,size:120.0,color:"#FFFFFF",bold:false,italic:false,align:0,hint:"line 2"},
        E::T{slot:2,x:60.0,y:320.0,w:620.0,h:140.0,size:120.0,color:"#F97316",bold:false,italic:false,align:0,hint:"line 3"},
        E::T{slot:3,x:70.0,y:490.0,w:560.0,h:60.0,size:30.0,color:"#D6D3D1",bold:true,italic:false,align:0,hint:"line 4"},
        E::S{kind:0,x:70.0,y:570.0,w:360.0,h:80.0,fill:"#FFFFFF",radius:40.0},
        E::T{slot:4,x:90.0,y:592.0,w:320.0,h:45.0,size:27.0,color:"#0C0A09",bold:true,italic:false,align:1,hint:"line 5"},
        E::S{kind:0,x:730.0,y:190.0,w:500.0,h:400.0,fill:"#1C1917",radius:24.0},
        E::T{slot:5,x:760.0,y:570.0,w:440.0,h:0.0,size:10.0,color:"#0C0A09",bold:false,italic:false,align:1,hint:"line 6"},
        E::T{slot:6,x:760.0,y:590.0,w:440.0,h:50.0,size:44.0,color:"#F97316",bold:false,italic:false,align:1,hint:"line 7"}
    ]},
    Layout{slug:"yt-cooking-thumb",bg:"#FFF7ED",slots:5,els:&[
        E::S{kind:1,x:720.0,y:80.0,w:560.0,h:560.0,fill:"#FED7AA",radius:0.0},
        E::T{slot:0,x:70.0,y:120.0,w:620.0,h:60.0,size:25.0,color:"#EA580C",bold:true,italic:false,align:0,hint:"line 1"},
        E::T{slot:1,x:65.0,y:190.0,w:660.0,h:130.0,size:86.0,color:"#431407",bold:true,italic:false,align:0,hint:"line 2"},
        E::T{slot:2,x:65.0,y:310.0,w:660.0,h:130.0,size:86.0,color:"#EA580C",bold:true,italic:false,align:0,hint:"line 3"},
        E::L{x:70.0,y:470.0,w:120.0,h:0.0,color:"#EA580C",thick:6.0},
        E::T{slot:3,x:70.0,y:500.0,w:620.0,h:60.0,size:31.0,color:"#7C2D12",bold:false,italic:true,align:0,hint:"line 4"},
        E::S{kind:0,x:70.0,y:580.0,w:560.0,h:90.0,fill:"#431407",radius:45.0},
        E::T{slot:4,x:90.0,y:605.0,w:520.0,h:50.0,size:30.0,color:"#FFF7ED",bold:true,italic:false,align:1,hint:"line 5"}
    ]},
];
