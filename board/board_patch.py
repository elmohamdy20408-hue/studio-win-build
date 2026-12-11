"""Wire the Research Board into the tree (run from the crate root, the folder that holds crates/).
Every anchor must be found exactly once, or the build stops here."""
import sys

def edit(path, pairs):
    s = open(path, encoding="utf-8").read()
    if "research-board" in s or "research_board" in s:
        print("ALREADY-WIRED", path)
        return
    for old, new in pairs:
        if s.count(old) != 1:
            print("ANCHOR-MISSING", path, repr(old[:70]), s.count(old))
            sys.exit(1)
        s = s.replace(old, new, 1)
    open(path, "w", encoding="utf-8").write(s)
    print("WIRED", path)

edit("crates/concat/ui/app.slint", [
    ('import { AnatomyLibrary } from "dialogs/anatomy-library.slint";',
     'import { AnatomyLibrary } from "dialogs/anatomy-library.slint";\nimport { ResearchBoard } from "dialogs/research-board.slint";'),
    ('    property <bool> anatomy-library-open;',
     '    property <bool> anatomy-library-open;\n'
     '    property <bool> research-board-open;\n'
     '    in-out property <[string]> board-head;\n'
     '    in-out property <[string]> board-stages;\n'
     '    in-out property <[string]> board-rows;\n'
     '    in-out property <[string]> board-cells;\n'
     '    in-out property <[string]> board-notes;\n'
     '    in-out property <[string]> board-link-labels;\n'
     '    in-out property <[string]> board-link-urls;\n'
     '    in-out property <[string]> board-rec;\n'
     '    in-out property <string> board-status;\n'
     '    callback board-open-link(string);\n'
     '    callback board-export-png();'),
    ('root.anatomy-library-open || root.software-roadmap-open',
     'root.anatomy-library-open || root.research-board-open || root.software-roadmap-open'),
    ('                if (root.anatomy-library-open) { root.anatomy-library-open = false; return accept; }',
     '                if (root.research-board-open) { root.research-board-open = false; return accept; }\n'
     '                if (root.anatomy-library-open) { root.anatomy-library-open = false; return accept; }'),
    ('                open-anatomy-library => { root.anatomy-library-open = true; }',
     '                open-anatomy-library => { root.anatomy-library-open = true; }\n'
     '                open-research-board => { root.research-board-open = true; }'),
    ('    AnatomyLibrary {\n        open: root.anatomy-library-open;',
     '    ResearchBoard {\n'
     '        open: root.research-board-open;\n'
     '        head: root.board-head;\n'
     '        stages: root.board-stages;\n'
     '        rows: root.board-rows;\n'
     '        cells: root.board-cells;\n'
     '        notes: root.board-notes;\n'
     '        link-labels: root.board-link-labels;\n'
     '        link-urls: root.board-link-urls;\n'
     '        rec: root.board-rec;\n'
     '        status: root.board-status;\n'
     '        closed => { root.research-board-open = false; }\n'
     '        open-link(url) => { root.board-open-link(url); }\n'
     '        export-png => { root.board-export-png(); }\n'
     '    }\n\n'
     '    AnatomyLibrary {\n        open: root.anatomy-library-open;'),
])

edit("crates/concat/ui/title-bar.slint", [
    ('    callback open-anatomy-library();',
     '    callback open-anatomy-library();\n    callback open-research-board();'),
    ('            clicked => { root.open-anatomy-library(); }\n        }\n',
     '            clicked => { root.open-anatomy-library(); }\n        }\n\n'
     '        if !root.minimal: MenuLabel {\n'
     '            label: "Research Board";\n'
     '            clicked => { root.open-research-board(); }\n'
     '        }\n'),
])

edit("crates/concat/src/lib.rs", [
    ('mod anatomy;', 'mod anatomy;\nmod research_board;'),
    ('    // Manual local board. No image model, network upload or automatic analysis.',
     '''    // Research Board: competitor flows, notes with source links, recommended flow.
    {
        let (flat, note) = research_board::load();
        let list = |v: Vec<String>| {
            slint::ModelRc::from(std::rc::Rc::new(slint::VecModel::from(
                v.into_iter().map(slint::SharedString::from).collect::<Vec<_>>(),
            )))
        };
        app.set_board_head(list(flat.head));
        app.set_board_stages(list(flat.stages));
        app.set_board_rows(list(flat.rows));
        app.set_board_cells(list(flat.cells));
        app.set_board_notes(list(flat.notes));
        app.set_board_link_labels(list(flat.link_labels));
        app.set_board_link_urls(list(flat.link_urls));
        app.set_board_rec(list(flat.rec));
        app.set_board_status(note.into());
    }
    app.on_board_open_link(move |url| {
        Shell::with(|_, app| match research_board::open_link(url.as_str()) {
            Ok(()) => app.set_board_status(format!("Opened {url} in the browser.").into()),
            Err(error) => app.set_board_status(format!("Could not open the link: {error}").into()),
        });
    });
    app.on_board_export_png(move || {
        Shell::with(|_, app| {
            let saved = (|| -> Result<std::path::PathBuf, String> {
                let snap = app.window().take_snapshot().map_err(|e| e.to_string())?;
                let (w, h) = (snap.width() as usize, snap.height() as usize);
                let (x, y, cw, ch) = research_board::crop_rect(w, h, app.window().scale_factor(), 1280.0, 876.0);
                let pixels = research_board::crop_rgba(snap.as_bytes(), w, x, y, cw, ch);
                research_board::save_png(&pixels, cw, ch)
            })();
            match saved {
                Ok(path) => app.set_board_status(format!("Saved the board picture: {}", path.display()).into()),
                Err(error) => app.set_board_status(format!("Could not save the picture: {error}").into()),
            }
        });
    });

    // Manual local board. No image model, network upload or automatic analysis.'''),
])
