# Measuring "working tools" (qualify.ps1)

The number we report has to match this definition: a tool opens from the UI,
runs on a real clip, and produces a visible result. This harness measures
exactly that, one row per tool, and nothing else.

## What it needs

- A Windows machine with an interactive desktop (GitHub-hosted `windows-latest` works).
- The built app folder (`concat.exe` + DLLs) and `resources-studio.tgz` unpacked next to it.
- A real clip at `drive/clips/1-31-gulf.mp4` (already in the repo harness).

## How to run

Workflow (preferred): Actions -> `qualify` -> Run workflow.

    artifact_run_id: the run that holds the built studio-windows artifact
    tabs:  Filters,Transitions,Titles,Effects,Audio
    cats:  Ads,Championship,Bodybuilding,Interviews,Social,Wedding,Retro,Portrait,Color,Everyday,Stylised

Locally:

    $env:EXE="C:\app\concat.exe"; $env:OUT="C:\out"; $env:TABS="Filters"; $env:CATS="Color"
    pwsh -File drive\qualify.ps1

First run: use one tab and one category (`TABS=Filters`, `CATS=Color`), then open
10 `base-*.png` / `card-*.png` pairs and confirm the threshold is not lying to us
in either direction. Only then run all tabs.

## What comes out

- `ledger.csv` - one row per tool tried: `ts,tab,category,tool,diff_fraction,mean_abs,verdict,note,base_png,card_png`
- `summary.json` - `tools_tried`, `tools_pass`, `tools_fail`, `crashed`, `per_tab`
- one screenshot pair per tool (`base-*.png` before the click, `card-*.png` after)

The reported number is `tools_pass`. A tool with `verdict=fail` and note
`no visible change` did not meet the definition, whatever the code says.
If the app dies mid-run, the row that killed it says `app exited after click`
and the run stops there; everything after it was never measured.

## Limits you must state with the number

- Only tools that appear as cards in the tabs we drove are covered. Tabs not in
  `TABS`, and panels that open from a menu instead of a card, are not measured.
- The proof is a changed preview, not an exported file. Export is a separate step.
- Audio tools can change sound without changing the picture; they will show as
  `fail` here and need their own check.
- Threshold (`DIFF_FRACTION_MIN`, default 0.005 of sampled pixels changing by
  more than 8/255) is a judgement call. Calibrate it on the first run.
