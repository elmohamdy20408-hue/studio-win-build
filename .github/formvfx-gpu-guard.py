#!/usr/bin/env python3
"""Turn a D3DCompile refusal of the pointwise shader into an error the engine
reports, instead of a validation panic that takes the whole process down."""
import pathlib
import sys

OLD = """    let pipe = |entry: &str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: None, module: &module, entry_point: Some(entry), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None });
    let pipes = Pipes { composite: pipe("composite"), box_h: pipe("box_h"), box_v: pipe("box_v"), half: pipe("half"), pointwise: pipe("pointwise") };
"""

NEW = """    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let pipe = |entry: &str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: None, module: &module, entry_point: Some(entry), compilation_options: wgpu::PipelineCompilationOptions::default(), cache: None });
        Pipes { composite: pipe("composite"), box_h: pipe("box_h"), box_v: pipe("box_v"), half: pipe("half"), pointwise: pipe("pointwise") }
    }));
    let pipes = match built {
        Ok(pipes) => pipes,
        Err(_) => return Err("the GPU could not build its compute pipelines (D3DCompile refused the pointwise shader), so this engine renders on the CPU".to_string()),
    };
"""


def main() -> int:
    path = pathlib.Path(sys.argv[1])
    text = path.read_text(encoding="utf-8")
    if NEW.strip() in text:
        print("already patched")
        return 0
    if OLD not in text:
        print("the pipeline block is not where it was; the file changed upstream")
        return 1
    path.write_text(text.replace(OLD, NEW), encoding="utf-8")
    print(f"patched {path}")
    for line in path.read_text(encoding="utf-8").splitlines():
        if "catch_unwind" in line or "could not build its compute" in line or "Ok(pipes)" in line:
            print("  " + line.strip())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
